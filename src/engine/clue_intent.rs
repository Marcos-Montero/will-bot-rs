//! Stall interpretation uses the information available before the giver acted.
//! Adapted from Will-Bot's H-Group interpret-stall.js.
use super::{beliefs::Game, clues::evaluate_for_stall, discard::DiscardState};
use crate::model::{Clue, Event};

pub(super) enum Result {
    Stall(u8),
    Asymmetric,
}

pub(super) struct Stall {
    before: Game,
    giver: usize,
    target: usize,
    clue: Clue,
    focus: usize,
    chop: bool,
    severity: u8,
}

impl Stall {
    pub fn before(game: &Game, event: &Event, focus: Option<(usize, bool, bool)>) -> Option<Self> {
        let Event::Clue {
            giver,
            target,
            clue,
            list,
        } = event
        else {
            return None;
        };
        let (focus, chop, old) = focus?;
        let s = &game.state;
        let hand = s.hands.get(*giver)?;
        let common = &game.common;
        let playable = hand
            .iter()
            .any(|&o| super::play_order::certain_play(game, s, common, *giver, o));
        let trash = hand.iter().any(|&o| common.trash(s, o));
        if playable || (trash && s.clue_tokens < 8) {
            return None;
        }
        let giver_chop = hand.iter().rev().copied().find(|&o| {
            let t = &common.thoughts[o];
            !t.touched(s.deck[o].clued) && !t.chop_moved
        });
        let severity = if s.clue_tokens == 8 && s.turn != 1 {
            4
        } else if giver_chop.is_none() && !trash {
            3
        } else if matches!(
            game.discard_state,
            Some(DiscardState::Scream | DiscardState::Shout)
        ) || game
            .dda
            .is_some_and(|id| giver_chop.is_some_and(|o| common.thoughts[o].possible.contains(id)))
        {
            2
        } else {
            u8::from(game.early_game)
        };
        if severity == 0 {
            return None;
        }
        let five = *clue == (Clue { kind: 1, value: 5 })
            && !old
            && !chop
            && !common.thoughts[focus].chop_moved;
        if !five
            && (severity < 2
                || !old && !chop && (severity < 4 || list.contains(&s.hands[*target][0])))
        {
            return None;
        }
        let mut before = game.clone();
        before.no_stall_recurse = true;
        Some(Self {
            before,
            giver: *giver,
            target: *target,
            clue: *clue,
            focus,
            chop,
            severity,
        })
    }

    fn kind(&self, game: &Game, list: &[usize]) -> Option<u8> {
        let s = &game.state;
        let common = &game.common;
        let t = &common.thoughts[self.focus];
        let face = s.deck[self.focus].identity;
        // A trash push can focus an untouched order beyond the touched chop.
        let fresh = list.contains(&self.focus) && !self.before.state.deck[self.focus].clued;
        let trash = if self.target == s.seat {
            game.thoughts[self.focus]
                .possible
                .iter()
                .all(|id| s.is_basic_trash(id))
        } else {
            face.is_some_and(|id| s.is_basic_trash(id))
        };
        if self.chop
            && face.is_some_and(|id| {
                (s.is_critical(id) && (self.clue.kind == 1 || id.rank != 5))
                    || self.clue.kind == 1 && id.rank == 2 && !s.is_basic_trash(id)
            })
        {
            return None;
        }
        if fresh && (t.inferred.iter().all(|id| s.is_playable(id)) || trash) {
            return None;
        }
        if fresh && !self.chop && !t.was_chop_moved && self.clue == (Clue { kind: 1, value: 5 }) {
            return Some(0);
        }
        if self.severity < 2 {
            return None;
        }

        let mut new_touched = 0;
        let mut fill = 0;
        for &o in list {
            let old = &self.before.common.thoughts[o];
            let after = &common.thoughts[o];
            if after.possible.len() >= old.possible.len() {
                continue;
            }
            if !self.before.state.deck[o].clued && old.finesse.is_none() && !old.called_to_play {
                new_touched += 1;
            } else if after.possible.len() == 1
                || s.deck[o]
                    .identity
                    .is_none_or(|id| after.inferred.contains(id))
            {
                fill += 1;
            }
        }
        let mut updated = common.clone();
        updated.update_stacks(s, &game.connections.disproved_foci(s));
        let gains = (updated.hypo_plays & !self.before.common.hypo_plays).count_ones();
        let tempo_value = f64::from(gains) * 0.5 + f64::from(fill) * 0.01;
        let minimum = 1.0
            - if s.player_count() == 2 { 0.5 } else { 0.0 }
            - if s.in_endgame() { 10.0 } else { 0.0 };
        if new_touched == 0 && gains > 0 && tempo_value < minimum {
            return Some(1);
        }
        if new_touched == 0 && fill > 0 {
            return Some(2);
        }
        if self.severity >= 3
            && self.chop
            && (game.chop(self.target).is_some()
                || s.hands[self.target]
                    .iter()
                    .any(|&o| common.playable(s, o) || common.trash(s, o)))
        {
            return Some(3);
        }
        if self.severity == 4 && fresh && !list.contains(&s.hands[self.target][0]) {
            return Some(4);
        }
        (new_touched == 0 && fill == 0).then_some(5)
    }

    pub fn resolve(&self, game: &Game, list: &[usize]) -> Option<Result> {
        let kind = self.kind(game, list)?;
        if game.no_stall_recurse {
            return Some(Result::Stall(kind));
        }
        let s = &self.before.state;
        let full = (1u8 << s.player_count()) - 1;
        let mut considers_stall = full;
        let severity = [0, 1, 2, 2, 2, 5][usize::from(kind)];
        for target in 0..s.player_count() {
            if target == self.giver || target == s.seat {
                continue;
            }
            for (clue_kind, values) in [(1, 1..6), (0, 0..5)] {
                for value in values {
                    let clue = Clue {
                        kind: clue_kind,
                        value,
                    };
                    if target == self.target && clue == self.clue {
                        continue;
                    }
                    let Some((c, reactors)) = evaluate_for_stall(&self.before, target, clue, game)
                    else {
                        continue;
                    };
                    let better_stall = c.stall.is_some_and(|stall| {
                        stall < severity
                            && (stall != 0 || game.level >= 2 && !self.before.stalled_five)
                    });
                    if c.expected || better_stall {
                        considers_stall &= (1 << target) | reactors;
                        if considers_stall == 0 {
                            return None;
                        }
                    }
                }
            }
        }
        if considers_stall == full {
            Some(Result::Stall(kind))
        } else if self.giver == s.seat {
            Some(Result::Asymmetric)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Observation, Variant};

    #[test]
    fn unrelated_playable_does_not_make_an_impossible_focus_valid() {
        // Rainbow seed 1401. After a purple clue to the third player, the
        // clue giver cannot reach the red three or the rainbow four by finesse.
        let mut events = Vec::new();
        for (seat, hand) in [
            [(-1, -1); 5],
            [(4, 2), (1, 2), (0, 2), (5, 4), (5, 3)],
            [(0, 3), (4, 4), (5, 1), (3, 2), (1, 2)],
        ]
        .iter()
        .enumerate()
        {
            for &(suit_index, rank) in hand {
                events.push(Event::Draw {
                    player_index: seat,
                    order: events.len(),
                    suit_index,
                    rank,
                });
            }
        }
        let mut game = Game::replay(&Observation {
            variant: Variant::Rainbow,
            level: 2,
            seat: 0,
            hand_size: 5,
            player_count: 3,
            events,
        })
        .unwrap();
        let purple = Clue { kind: 0, value: 4 };
        game.apply(&Event::Clue {
            giver: 0,
            target: 2,
            clue: purple,
            list: game.state.touched(2, purple),
        })
        .unwrap();
        game.apply(&Event::Turn {
            num: 1,
            current_player_index: 1,
        })
        .unwrap();
        for (giver, target, clue) in [
            (1, 2, Clue { kind: 0, value: 0 }),
            (2, 1, Clue { kind: 1, value: 4 }),
        ] {
            let mut hypothetical = game.clone();
            hypothetical.state.current_player = giver;
            hypothetical.hypothetical = true;
            hypothetical
                .apply(&Event::Clue {
                    giver,
                    target,
                    clue,
                    list: game.state.touched(target, clue),
                })
                .unwrap();
            assert!(
                !hypothetical.last_clue_matches,
                "giver {giver} target {target} received {clue:?}"
            );
        }
    }
}

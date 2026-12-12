//! Interpret H-Group discards using the public reveal and the observing seat's
//! beliefs. See upstream interpret-discard.js, sarcastic.js and special-discards.js.
use super::{beliefs::Game, elimination::Link, play_order::card_value};
use crate::model::{Event, Identity, IdentitySet};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DiscardState {
    Scream,
    Shout,
    Gen,
}

/// A scream can instead have generated a token for the next player's save.
/// The player giving that save cannot see the earlier discard as generation.
pub(super) fn resolve_generation(
    game: &mut Game,
    prior: Option<DiscardState>,
    giver: usize,
    target: usize,
) -> Option<usize> {
    let state = &game.state;
    if prior == Some(DiscardState::Scream)
        && game.last_clue_save
        && giver != state.seat
        && state.next_player(giver) == target
        && state.player_count() > 2
    {
        if let Some(&order) = state.hands[giver]
            .iter()
            .find(|&&o| game.thoughts[o].chop_moved)
        {
            game.thoughts[order].chop_moved = false;
            return Some(order);
        }
    }
    None
}

pub struct Discard {
    actor: usize,
    order: usize,
    slot: usize,
    id: Identity,
    failed: bool,
    before_trash: Vec<usize>,
    old_chop: Option<usize>,
    trash_order_chop: Option<usize>,
    can_blind_play: bool,
    was_hypo_play: bool,
}

fn touched(g: &Game, o: usize) -> bool {
    g.common.thoughts[o].touched(g.state.deck[o].clued)
}
fn chop(g: &Game, p: usize) -> Option<usize> {
    g.state.hands[p]
        .iter()
        .rev()
        .copied()
        .find(|&o| !touched(g, o) && !g.common.thoughts[o].chop_moved)
}
fn loaded(g: &Game, p: usize) -> bool {
    g.state.hands[p]
        .iter()
        .any(|&o| g.common.playable(&g.state, o) || g.common.trash(&g.state, o))
}

impl Discard {
    pub fn before(g: &Game, event: &Event) -> Option<Self> {
        let Event::Discard {
            player_index: actor,
            order,
            suit_index,
            rank,
            failed,
        } = *event
        else {
            return None;
        };
        let s = &g.state;
        let hand = s.hands.get(actor)?;
        let slot = hand.iter().position(|&held| held == order)?;
        let before_trash: Vec<_> = hand
            .iter()
            .copied()
            .filter(|&o| g.common.trash(s, o) && (touched(g, o) || g.common.thoughts[o].chop_moved))
            .collect();
        let old_chop = chop(g, actor);
        let trash_order_chop = if g.level >= 14 {
            let ordered: Vec<_> = hand
                .iter()
                .copied()
                .filter(|&o| {
                    g.common.thoughts[o].possibilities().iter().all(|id| {
                        s.is_basic_trash(id)
                            || hand.iter().copied().any(|n| {
                                n != o
                                    && touched(g, n)
                                    && g.common.identity(s, n, true, true) == Some(id)
                                    && s.deck[n].identity.is_none_or(|known| known == id)
                                    && !g.common.links.iter().any(|l| l.orders.contains(&o))
                            })
                    })
                })
                .collect();
            ordered.iter().position(|&n| n == order).and_then(|offset| {
                let offset = offset + usize::from(hand.iter().any(|&o| g.common.playable(s, o)));
                let target = (actor + offset) % s.player_count();
                (target != actor).then(|| chop(g, target)).flatten()
            })
        } else {
            None
        };
        let t = &g.common.thoughts[order];
        let can_blind_play = t.chop_moved && t.possible.iter().any(|id| s.is_playable(id));
        Some(Self {
            actor,
            order,
            slot,
            id: Identity { suit_index, rank },
            failed,
            before_trash,
            old_chop,
            trash_order_chop,
            can_blind_play,
            was_hypo_play: g.common.hypo_plays & (1 << order) != 0,
        })
    }

    fn sarcastic(&self, g: &mut Game, patches: &mut u64) -> Vec<usize> {
        let s = &g.state;
        let me = &g.players[s.seat];
        let id = self.id;
        let visible = s
            .hands
            .iter()
            .flatten()
            .any(|&o| me.identity(s, o, true, s.deck[o].owner == s.seat) == Some(id));
        let mut targets = Vec::new();
        if !visible {
            if self.actor == s.seat {
                return Vec::new();
            }
            targets = super::signals::sarcastic_targets(g, s.seat, me, self.id);
        } else {
            for i in 0..s.player_count() {
                let p = (s.seat + i) % s.player_count();
                if p == self.actor {
                    continue;
                }
                let slots = super::signals::sarcastic_targets(g, p, &g.common, self.id);
                if slots
                    .iter()
                    .any(|&o| me.identity(s, o, p == s.seat, false) == Some(id))
                {
                    targets = slots;
                    break;
                }
            }
        }
        let ids = IdentitySet::singleton(id);
        // A sarcastic discard writes to every compatible card. The same
        // public inference can restore a face eliminated by a private view.
        for &order in &targets {
            *patches |= 1 << order;
            if !visible || targets.len() != 1 {
                g.common.thoughts[order].trash = false;
            }
        }
        if let [o] = targets.as_slice() {
            g.common.thoughts[*o].inferred = ids;
        } else {
            let lock =
                s.player_count() == 2 && chop(g, self.actor).is_none() && !loaded(g, self.actor);
            for &o in &targets {
                g.common.thoughts[o].inferred = g.common.thoughts[o].inferred.union(ids);
            }
            if !targets.is_empty() {
                g.common.links.push(Link {
                    orders: targets.clone(),
                    identities: ids,
                    promised: true,
                });
            }
            if lock {
                for &o in &s.hands[s.next_player(self.actor)] {
                    if !touched(g, o) {
                        g.common.thoughts[o].mark_chop_moved();
                    }
                }
            }
        }
        targets
    }

    fn special(&self, g: &mut Game) -> Vec<usize> {
        let s = &g.state;
        let playable = s.is_playable(self.id) || self.was_hypo_play;
        for p in (0..s.player_count())
            .filter(|&p| p != s.seat)
            .chain(std::iter::once(s.seat))
        {
            if p == self.actor {
                continue;
            }
            let mut stacks = s.stacks.clone();
            let mut chain = Vec::new();
            for &o in &s.hands[p] {
                if touched(g, o) {
                    continue;
                }
                if s.deck[o].identity == Some(self.id)
                    || (p == s.seat
                        && s.deck[o].identity.is_none()
                        && g.common.thoughts[o].possible.contains(self.id))
                {
                    let mut targets: Vec<_> = chain.iter().map(|&(n, _)| n).collect();
                    targets.push(o);
                    for (n, ids) in chain {
                        let t = &mut g.common.thoughts[n];
                        t.inferred = t.inferred.intersect(ids);
                        t.gd = true;
                        t.trash = false;
                        t.finesse_ids = ids;
                        t.hidden = true;
                    }
                    let t = &mut g.common.thoughts[o];
                    t.inferred = t.inferred.intersect(IdentitySet::singleton(self.id));
                    t.gd = playable;
                    t.trash = false;
                    if playable {
                        t.finesse_ids = IdentitySet::singleton(self.id);
                    }
                    t.known = !playable;
                    return targets;
                }
                if !playable {
                    break;
                }
                let Some(id) = s.deck[o].identity else {
                    break;
                };
                if stacks[id.suit_index as usize] + 1 != id.rank {
                    break;
                }
                let ids = IdentitySet::all(s.variant)
                    .iter()
                    .filter(|id| stacks[id.suit_index as usize] + 1 == id.rank)
                    .collect();
                chain.push((o, ids));
                stacks[id.suit_index as usize] = id.rank;
            }
        }
        Vec::new()
    }

    fn sdcm(&self, g: &Game) -> Option<DiscardState> {
        let s = &g.state;
        let next = s.next_player(self.actor);
        let second = s.next_player(next);
        let next_chop = chop(g, next);
        let next_loaded = loaded(g, next);
        if s.clue_tokens == 1 && next_chop.is_none() && !next_loaded {
            return None;
        }
        let locked_after_cm = s.clue_tokens == 2
            && next_chop.is_some()
            && !next_loaded
            && s.hands[next]
                .iter()
                .all(|&o| Some(o) == next_chop || touched(g, o) || g.common.thoughts[o].chop_moved);
        let playable = s.hands[self.actor].iter().any(|&o| g.common.playable(s, o));
        let scream = (s.clue_tokens == 1 || locked_after_cm)
            && self.old_chop == Some(self.order)
            && (playable || !self.before_trash.is_empty());
        let shout = playable
            && self.before_trash.contains(&self.order)
            && (s.is_basic_trash(self.id)
                || s.hands.iter().flatten().any(|&o| {
                    touched(g, o) && g.common.identity(s, o, true, false) == Some(self.id)
                }));
        let signal = if scream {
            DiscardState::Scream
        } else if shout {
            DiscardState::Shout
        } else {
            return None;
        };
        if s.player_count() > 2
            && s.clue_tokens == 1
            && (next_loaded
                || (second != s.seat
                    && !loaded(g, second)
                    && chop(g, second).is_some_and(|o| {
                        s.deck[o]
                            .identity
                            .is_some_and(|id| card_value(g, id, o) >= 4)
                    })))
        {
            Some(DiscardState::Gen)
        } else {
            Some(signal)
        }
    }

    fn positional(&self, g: &mut Game) {
        let s = &g.state;
        let Some(expected) = self.before_trash.first().copied().or(self.old_chop) else {
            return;
        };
        if (self.failed && self.can_blind_play) || (!self.failed && self.order == expected) {
            return;
        }
        let count = if self.failed && self.order != expected {
            2
        } else {
            1
        };
        let mut targets = Vec::new();
        let possibilities = |p: usize| {
            let v = &g.players[p];
            IdentitySet::all(s.variant)
                .iter()
                .filter(|&id| {
                    v.hypo_stacks[id.suit_index as usize] + 1 == id.rank
                        && !s.is_basic_trash(id)
                        && !s.hands.iter().flatten().any(|&o| {
                            ((touched(g, o) || g.common.thoughts[o].chop_moved)
                                && s.deck[o].identity.is_none_or(|face| face == id)
                                && g.common.identity(s, o, true, false) == Some(id))
                                || ((s.deck[o].owner == p || s.deck[o].owner == self.actor)
                                    && v.hypo_plays & (1 << o) != 0
                                    && s.deck[o]
                                        .identity
                                        .or_else(|| v.identity(s, o, true, false))
                                        .is_some_and(|actual| {
                                            actual.suit_index == id.suit_index
                                                && actual.rank < id.rank
                                        }))
                        })
                })
                .collect::<IdentitySet>()
        };
        for offset in 1..s.player_count() {
            let p = (self.actor + offset) % s.player_count();
            if p == s.seat {
                continue;
            }
            if let Some(&o) = s.hands[p].get(self.slot) {
                if g.connections.ignored().iter().any(|&(turn, order, _)| turn == s.turn && order == o) {
                    continue;
                }
                let ids = possibilities(p);
                if s.deck[o].identity.is_some_and(|id| ids.contains(id)) && !g.common.playable(s, o)
                {
                    targets.push((o, ids));
                }
            }
        }
        if targets.len() < count && self.actor != s.seat {
            if let Some(&o) = s.hands[s.seat].get(self.slot) {
                let ids = possibilities(s.seat);
                if !g.players[s.seat].thoughts[o]
                    .inferred
                    .intersect(ids)
                    .is_empty()
                {
                    targets.push((o, ids));
                }
            }
            if targets.len() != count {
                return;
            }
        }
        let start = targets.len().saturating_sub(count);
        let mut steps = Vec::new();
        for &(o, ids) in &targets[start..] {
            let t = &mut g.common.thoughts[o];
            t.inferred = t.inferred.intersect(ids);
            t.focused = true;
            t.called_to_play = !s.deck[o].clued;
            steps.push((o, t.inferred));
        }
        if !steps.is_empty() {
            g.connections.intentional_discard = Some(self.order);
            g.connections.record_positional(s.turn, steps);
        }
    }

    pub fn apply(self, g: &mut Game, patches: &mut u64) {
        let s = &g.state;
        let next = s.next_player(self.actor);
        if g.connections.contains_connector(self.order) {
            if self.failed && g.connections.finesses_while_finessed[self.actor].contains(self.id) {
                g.connections.intentional_discard = Some(self.order);
                return;
            }
            let eligible = !self.failed
                && !s.is_basic_trash(self.id)
                && (s.deck[self.order].clued || g.level >= 10 && touched(g, self.order));
            let mut transfers = if eligible {
                self.sarcastic(g, patches)
            } else {
                Vec::new()
            };
            if eligible && g.level >= 10 && transfers.is_empty() {
                transfers = self.special(g);
            }
            let (transferred, cancelled) = g
                .connections
                .discarded(&g.state, self.order, self.id, &transfers);
            g.discard_rewind = cancelled;
            if transferred {
                g.connections.intentional_discard = Some(self.order);
                return;
            }
        }
        let s = &g.state;
        if !s.is_basic_trash(self.id)
            && !s
                .hands
                .iter()
                .flatten()
                .any(|&o| g.common.identity(s, o, true, false) == Some(self.id))
        {
            if s.deck[self.order].clued
                && !self.failed
                && (!self.sarcastic(g, patches).is_empty()
                    || (g.level >= 10 && !self.special(g).is_empty()))
            {
                g.connections.intentional_discard = Some(self.order);
                return;
            }
            if g.level >= 9
                && g.state.player_count() > 2
                && g.state.is_critical(self.id)
                && chop(g, next).is_some_and(|o| g.common.thoughts[o].possible.contains(self.id))
            {
                g.dda = Some(self.id);
            }
        }
        if g.level >= 7 && !self.failed && !g.state.in_endgame() {
            if let Some(signal) = self.sdcm(g) {
                g.discard_state = Some(signal);
                if signal != DiscardState::Gen {
                    let move_chop = if signal == DiscardState::Shout {
                        self.trash_order_chop.or_else(|| chop(g, next))
                    } else {
                        chop(g, next)
                    };
                    if let Some(o) = move_chop {
                        g.common.thoughts[o].mark_chop_moved();
                    }
                }
                return;
            }
            if let Some(o) = self.trash_order_chop {
                g.common.thoughts[o].mark_chop_moved();
            }
        }
        if g.level >= 8 && (g.state.in_endgame() || g.state.max_score() - g.state.score() < 4) {
            self.positional(g);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Clue, Observation, Variant};

    // Based on upstream test/h-group/level-10.js, "understands a gentleman's
    // discard on us". Bob discards the playable yellow one Alice just clued.
    fn gentleman(level: u8) -> Observation {
        let mut events = Vec::new();
        let hands = ["xx xx xx xx", "y1 g4 b4 b2", "r1 y4 r4 y3", "y5 r5 b1 g5"];
        for (seat, hand) in hands.iter().enumerate() {
            for token in hand.split_whitespace().rev() {
                let (suit_index, rank) = if seat == 0 {
                    (-1, -1)
                } else {
                    (
                        "rygbp".find(&token[..1]).unwrap() as i8,
                        token[1..].parse().unwrap(),
                    )
                };
                events.push(Event::Draw {
                    player_index: seat,
                    order: events.len(),
                    suit_index,
                    rank,
                });
            }
        }
        events.extend([
            Event::Clue {
                giver: 0,
                target: 1,
                clue: Clue { kind: 0, value: 1 },
                list: vec![7],
            },
            Event::Turn {
                num: 1,
                current_player_index: 1,
            },
            Event::Discard {
                player_index: 1,
                order: 7,
                suit_index: 1,
                rank: 1,
                failed: false,
            },
            Event::Draw {
                player_index: 1,
                order: 16,
                suit_index: 1,
                rank: 3,
            },
            Event::Turn {
                num: 2,
                current_player_index: 2,
            },
        ]);
        Observation {
            opening: None,
            starting_seat: 0,
            variant: Variant::Base,
            level,
            player_count: 4,
            hand_size: 4,
            seat: 0,
            events,
        }
    }

    #[test]
    fn gentlemans_discard_marks_the_receivers_newest_untouched_card_at_ten() {
        let high = Game::replay(&gentleman(10)).unwrap();
        let low = Game::replay(&gentleman(9)).unwrap();
        let id = Identity {
            suit_index: 1,
            rank: 1,
        };
        assert_eq!(high.common.thoughts[3].inferred.only(), Some(id));
        assert!(high.common.thoughts[3].gd);
        assert!(high.playable(3));
        assert_eq!(high.state.deck[3].identity, None);
        assert!(!low.common.thoughts[3].gd);
    }
}

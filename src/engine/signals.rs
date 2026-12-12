//! H-Group convention discard selection. Adapted from Will-Bot 1.12.0
//! take-action.js, action-helper.js, urgent-actions.js and basics/helper.js.
//! SPDX-License-Identifier: GPL-3.0-only
use super::{
    beliefs::Game,
    elimination::View,
    play_order::{card_value, value_for},
};
use crate::model::{Action, Event, Identity, IdentitySet, State};

pub(super) fn sarcastic_targets(game: &Game, seat: usize, view: &View, id: Identity) -> Vec<usize> {
    let s = &game.state;
    let known: Vec<_> = s.hands[seat]
        .iter()
        .copied()
        .filter(|&o| view.identity(s, o, true, true) == Some(id))
        .collect();
    if !known.is_empty() {
        return known;
    }
    s.hands[seat]
        .iter()
        .copied()
        .filter(|&o| {
            let t = &view.thoughts[o];
            (s.deck[o].clued || t.hidden)
                && t.possible.contains(id)
                && t.inferred
                    .only()
                    .is_none_or(|inference| inference.rank >= id.rank)
                && t.info_lock.is_none_or(|ids| ids.contains(id))
        })
        .collect()
}

pub fn sarcastic(game: &Game, discards: &[usize]) -> Option<(Action, &'static str)> {
    let s = &game.state;
    if game.level < 3 || s.clue_tokens == 8 {
        return None;
    }
    // take_action tests the first eligible discard only. A redundant signal on
    // this card resumes normal play selection, even if another discard exists.
    let &order = discards
        .iter()
        .find(|&&o| game.level >= 10 || s.deck[o].clued)?;
    let me = &game.players[s.seat];
    let id = me.identity(s, order, true, false)?;
    let duplicates: Vec<_> = s
        .hands
        .iter()
        .enumerate()
        .filter(|(p, _)| *p != s.seat)
        .flat_map(|(p, hand)| {
            hand.iter()
                .copied()
                .filter(move |&o| me.identity(s, o, false, false) == Some(id))
                .map(move |o| &game.players[p].thoughts[o])
        })
        .collect();
    let redundant = |ids: IdentitySet| ids.iter().all(|i| i == id || s.is_basic_trash(i));
    if duplicates.iter().all(|c| redundant(c.inferred)) {
        None
    } else if duplicates.iter().all(|c| redundant(c.possible)) {
        Some((Action::play(order), "duplicate-play"))
    } else {
        Some((Action::discard(order), "sarcastic-discard"))
    }
}

fn finesse_candidates(game: &Game, seat: usize) -> impl Iterator<Item = usize> + '_ {
    game.state.hands[seat]
        .iter()
        .copied()
        .filter(|&o| !game.common.thoughts[o].touched(game.state.deck[o].clued))
}

pub(super) fn targeted_gd(game: &Game, target: usize) -> Option<usize> {
    let s = &game.state;
    let me = &game.players[s.seat];
    for finesse in finesse_candidates(game, target) {
        let id = s.deck[finesse].identity?;
        if !s.is_playable(id) {
            break;
        }
        let own = s.hands[s.seat].iter().copied().find(|&o| {
            !game.common.thoughts[o].uncertain
                && game.common.playable(s, o)
                && me.identity(s, o, true, false) == Some(id)
        });
        if own.is_some()
            && sarcastic_targets(game, target, &game.common, id)
                .iter()
                .all(|&o| s.deck[o].identity.is_some_and(|face| s.is_playable(face)))
        {
            return own;
        }
    }
    None
}

fn baton_target(game: &Game, target: usize) -> Option<usize> {
    let s = &game.state;
    if s.hands[target]
        .iter()
        .filter(|&&o| !s.deck[o].clued)
        .count()
        <= 2
    {
        return None;
    }
    let finesse = finesse_candidates(game, target).next()?;
    let id = s.deck[finesse].identity?;
    if s.is_playable(id)
        || s.is_basic_trash(id)
        || !sarcastic_targets(game, target, &game.common, id).is_empty()
    {
        return None;
    }
    s.hands[s.seat]
        .iter()
        .copied()
        .find(|&o| s.deck[o].clued && game.players[s.seat].identity(s, o, true, false) == Some(id))
}

fn loaded(s: &State, view: &View, seat: usize) -> bool {
    s.hands[seat]
        .iter()
        .any(|&o| view.playable(s, o) || view.trash(s, o))
}

pub fn special(game: &Game, baton: bool) -> Option<Action> {
    let s = &game.state;
    if game.level < 10 || s.pace() < 2 * s.player_count() as i32 {
        return None;
    }
    let me = &game.players[s.seat];
    (0..s.player_count())
        .filter(|&target| target != s.seat)
        .find_map(|target| {
            if baton {
                return baton_target(game, target).map(Action::discard);
            }
            let no_value = game.chop(target).map_or_else(
                || loaded(s, me, target),
                |o| {
                    s.deck[o]
                        .identity
                        .is_some_and(|id| card_value(game, id, o) == 0)
                },
            );
            if no_value {
                None
            } else {
                targeted_gd(game, target).map(Action::discard)
            }
        })
}

pub fn shout(game: &Game, has_play: bool, trash: Option<usize>) -> Option<Action> {
    let s = &game.state;
    let next = s.next_player(s.seat);
    let me = &game.players[s.seat];
    let discard = trash?;
    if game.level < 7 || s.clue_tokens > 2 || !has_play || loaded(s, me, next) {
        return None;
    }
    let old = game.chop(next)?;
    if card_value(game, s.deck[old].identity?, old) < 1 {
        return None;
    }
    let mut moved = me.clone();
    moved.thoughts[old].chop_moved = true;
    let new = s.hands[next].iter().rev().copied().find(|&o| {
        let t = &moved.thoughts[o];
        !t.chop_moved && !t.touched(s.deck[o].clued)
    })?;
    (value_for(game, &moved, s.deck[new].identity?, new) == 0).then_some(Action::discard(discard))
}

fn certain_playable(game: &Game, seat: usize, order: usize) -> bool {
    let s = &game.state;
    let view = &game.players[seat];
    if !view.playable(s, order) {
        return false;
    }
    let t = &view.thoughts[order];
    let known = |ids: IdentitySet| {
        ids.iter().all(|i| s.is_basic_trash(i) || s.is_playable(i))
            && ids.iter().any(|i| s.is_playable(i))
    };
    known(t.possible)
        || t.focused && t.info_lock.is_some_and(known) && !game.connections.waiting_on_focus(order)
        || (!t.uncertain || seat == s.seat)
            && !game.connections.conflicts_with_play(game, seat, order)
}

// Forecast a play using the acting player's belief. The replacement is unknown
// to the forecast, as in simulate_action with an empty future-deck identity.
fn after_play(game: &Game, seat: usize, order: usize, id: Identity) -> Option<Game> {
    let mut after = game.clone();
    after.hypothetical = true;
    after.rewind_enabled = false;
    after.no_stall_recurse = true;
    after.state.current_player = seat;
    after
        .apply_event(&Event::Play {
            player_index: seat,
            order,
            suit_index: id.suit_index,
            rank: id.rank,
        })
        .ok()?;
    if after.state.cards_left != 0 && !after.state.ended() {
        after
            .apply_event(&Event::Draw {
                player_index: seat,
                order: after.state.deck.len(),
                suit_index: -1,
                rank: -1,
            })
            .ok()?;
    }
    after
        .apply_event(&Event::Turn {
            num: after.state.turn,
            current_player_index: after.state.next_player(seat),
        })
        .ok()?;
    Some(after)
}

pub(super) fn connectable_simple(
    game: &Game,
    start: usize,
    target: usize,
    identity: Option<Identity>,
) -> bool {
    let s = &game.state;
    if identity.is_some_and(|id| s.is_playable(id)) {
        return true;
    }
    let mut playables = s.hands[start]
        .iter()
        .copied()
        .filter(|&o| certain_playable(game, start, o));
    if start == target {
        return playables.next().is_some();
    }
    let next = s.next_player(start);
    for o in playables {
        let Some(id) = game.players[start].identity(s, o, true, false) else {
            continue;
        };
        if let Some(after) = after_play(game, start, o, id) {
            if connectable_simple(&after, next, target, identity) {
                return true;
            }
        }
    }
    connectable_simple(game, next, target, identity)
}

pub fn positional(game: &Game, expected: usize) -> Option<Action> {
    let s = &game.state;
    if game.level < 8
        || s.pace() <= 0
        || !(s.in_endgame() || s.max_score() - s.score() == 1 && s.cards_left == 1)
    {
        return None;
    }
    let me = &game.players[s.seat];
    let valid_target = |seat: usize, slot: usize| {
        s.hands[seat].get(slot).is_some_and(|&o| {
            s.deck[o].identity.is_some_and(|id| {
                !s.is_basic_trash(id)
                    && !s.hands.iter().flatten().copied().any(|p| {
                        let t = &me.thoughts[p];
                        p != o
                            && (t.touched(s.deck[p].clued) || t.chop_moved)
                            && me.identity(s, p, false, false) == Some(id)
                            && s.deck[p].identity.is_none_or(|face| face == id)
                            && !me.links.iter().any(|link| {
                                link.orders.contains(&o) && link.identities.contains(id)
                            })
                    })
                    && me.hypo_stacks[id.suit_index as usize] + 1 == id.rank
                    && me.hypo_plays & (1 << o) == 0
                    && !s.hands[seat].iter().any(|&n| {
                        me.hypo_plays & (1 << n) != 0
                            && s.deck[n].identity.is_some_and(|before| {
                                before.suit_index == id.suit_index && before.rank < id.rank
                            })
                    })
                    && connectable_simple(game, s.seat, seat, Some(id))
            })
        })
    };
    let trash: Vec<_> = s.hands[s.seat]
        .iter()
        .copied()
        .filter(|&o| {
            me.thoughts[o].possible.iter().all(|id| {
                s.is_basic_trash(id)
                    || s.hands
                        .iter()
                        .flatten()
                        .copied()
                        .any(|p| p != o && me.identity(s, p, true, false) == Some(id))
            })
        })
        .collect();
    for distance in 1..s.player_count() {
        let target = (s.seat + distance) % s.player_count();
        for (slot, &o) in s.hands[s.seat].iter().enumerate() {
            if !trash.contains(&o) || !valid_target(target, slot) {
                continue;
            }
            // Upstream's second target uses seat distance as the slot index.
            let double = (distance + 1..s.player_count())
                .any(|j| valid_target((s.seat + j) % s.player_count(), j));
            if s.strikes < 2 && (double || o == expected) {
                return Some(Action::play(o));
            }
            if o != expected {
                return (s.clue_tokens < 8).then_some(Action::discard(o));
            }
        }
    }
    None
}

/// Stage choices before earlier-priority actions short-circuit take_action.
pub(super) fn inspect(game: &Game) -> serde_json::Value {
    let seat = game.state.seat;
    let plays = super::play_priority::rank(game);
    let trash = plays.trash.first().copied();
    let expected = plays
        .sarcastic
        .first()
        .copied()
        .or(trash)
        .or_else(|| game.chop(seat))
        .unwrap_or(usize::MAX);
    let targets: Vec<_> = (0..game.state.player_count())
        .filter(|&p| p != seat)
        .collect();
    serde_json::json!({
        "targetedGD": targets.iter().map(|&p| targeted_gd(game,p)).collect::<Vec<_>>(),
        "connectable": targets.iter().map(|&p| connectable_simple(game,seat,p,None)).collect::<Vec<_>>(),
        "gentlemansDiscard": special(game,false),
        "baton": special(game,true),
        "sarcastic": sarcastic(game,&plays.sarcastic),
        "shout": shout(game,plays.best.is_some(),trash),
        "positional": positional(game,expected)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Observation, Variant};

    fn deal() -> Game {
        let hands = [
            [(-1, -1); 5],
            [(1, 5), (2, 3), (3, 2), (2, 1), (0, 1)],
            [(1, 2), (2, 2), (4, 5), (3, 1), (4, 3)],
        ];
        let mut events = Vec::new();
        for (seat, hand) in hands.iter().enumerate() {
            for &(suit_index, rank) in hand {
                events.push(Event::Draw {
                    player_index: seat,
                    order: events.len(),
                    suit_index,
                    rank,
                });
            }
        }
        Game::replay(&Observation {
            variant: Variant::Base,
            level: 10,
            player_count: 3,
            hand_size: 5,
            seat: 0,
            events,
        })
        .unwrap()
    }

    fn infer(game: &mut Game, order: usize, id: Identity) {
        let ids = IdentitySet::singleton(id);
        game.common.thoughts[order].inferred = ids;
        for player in &mut game.players {
            player.thoughts[order].inferred = ids;
        }
        game.thoughts[order].inferred = ids;
    }

    #[test]
    fn gd_reaches_the_second_finesse_and_skips_an_uncertain_discard() {
        let mut game = deal();
        let id = game.state.deck[8].identity.unwrap();
        infer(&mut game, 4, id);
        game.common.thoughts[8].chop_moved = true;
        assert_eq!(targeted_gd(&game, 1), Some(4));
        game.common.thoughts[4].uncertain = true;
        assert_eq!(targeted_gd(&game, 1), None);
    }

    #[test]
    fn baton_can_target_a_player_with_trash_on_chop() {
        let mut game = deal();
        let id = Identity {
            suit_index: 0,
            rank: 2,
        };
        game.state.deck[9].identity = Some(id);
        game.state.stacks[1] = 5;
        game.state.deck[3].clued = true;
        infer(&mut game, 3, id);
        assert_eq!(special(&game, true), Some(Action::discard(3)));
    }

    #[test]
    fn redundant_first_sarcastic_returns_to_play_selection() {
        let mut game = deal();
        game.state.clue_tokens = 7;
        let first = game.state.deck[9].identity.unwrap();
        let second = game.state.deck[8].identity.unwrap();
        infer(&mut game, 4, first);
        infer(&mut game, 3, second);
        game.players[1].thoughts[9].inferred = IdentitySet::singleton(first);
        assert_eq!(sarcastic(&game, &[4, 3]), None);
        assert_eq!(
            sarcastic(&game, &[3]),
            Some((Action::discard(3), "sarcastic-discard"))
        );
    }

    #[test]
    fn shout_moves_a_valuable_chop_onto_safe_trash_when_next_is_unloaded() {
        let mut game = deal();
        game.state.clue_tokens = 1;
        game.state.stacks[2] = 3;
        assert_eq!(shout(&game, true, Some(3)), Some(Action::discard(3)));
        assert_eq!(shout(&game, false, Some(3)), None);
    }

    #[test]
    fn positional_discard_obeys_expected_slot_and_strike_limit() {
        let mut game = deal();
        game.state.stacks = vec![4, 5, 4, 4, 4];
        game.state.cards_left = 3;
        game.state.deck[9].identity = Some(Identity {
            suit_index: 3,
            rank: 5,
        });
        game.players[0].hypo_stacks = game.state.stacks.clone();
        game.players[0].hypo_plays = 1 << 12;
        game.players[0].thoughts[4].possible = IdentitySet::singleton(Identity {
            suit_index: 2,
            rank: 1,
        });
        assert_eq!(positional(&game, 0), None);
        game.state.clue_tokens = 7;
        assert_eq!(positional(&game, 0), Some(Action::discard(4)));
        assert_eq!(positional(&game, 4), Some(Action::play(4)));
        game.state.strikes = 2;
        assert_eq!(positional(&game, 4), None);
    }

    #[test]
    fn projected_opponent_play_has_an_unknown_replacement_and_can_connect() {
        let mut game = deal();
        let r1 = game.state.deck[9].identity.unwrap();
        infer(&mut game, 9, r1);
        game.players[1].thoughts[9].possible = IdentitySet::singleton(r1);
        let after = after_play(&game, 1, 9, r1).unwrap();
        assert_eq!(after.state.stacks[0], 1);
        assert_eq!(after.state.deck.last().unwrap().identity, None);
        assert_eq!(after.state.seat, 0);
        let r2 = Identity {
            suit_index: 0,
            rank: 2,
        };
        assert!(connectable_simple(&game, 0, 2, Some(r2)));
        assert!(connectable_simple(&game, 0, 1, None));
    }
}

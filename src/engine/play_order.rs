// Adapted from Will-Bot 1.12.0 H-Group action-helper.js and take-action.js.
use super::{beliefs::Game, chop_moves::ordered_ones};
use crate::model::{Identity, IdentitySet};

pub fn saved_elsewhere(
    game: &Game,
    view: &super::elimination::View,
    id: Identity,
    order: usize,
) -> bool {
    let s = &game.state;
    if view
        .links
        .iter()
        .any(|l| l.orders.contains(&order) && l.identities.contains(id))
    {
        return false;
    }
    s.hands.iter().flatten().any(|&p| {
        let t = &view.thoughts[p];
        p != order
            && (t.touched(s.deck[p].clued) || t.chop_moved)
            && s.deck[p].identity.is_none_or(|face| face == id)
            && view.identity(s, p, true, false) == Some(id)
    })
}

pub fn value_for(
    game: &Game,
    view: &super::elimination::View,
    identity: Identity,
    order: usize,
) -> i16 {
    let s = &game.state;
    if s.is_basic_trash(identity) || saved_elsewhere(game, view, identity, order) {
        return 0;
    }
    let visible = s
        .hands
        .iter()
        .flatten()
        .filter(|&&o| {
            view.identity(s, o, true, view.seat == Some(s.deck[o].owner)) == Some(identity)
        })
        .count();
    if visible > 1 {
        return 0;
    }
    if s.is_critical(identity) {
        return 5;
    }
    if identity.rank == 2 && visible == 1 {
        return 4;
    }
    5 - (i16::from(identity.rank) - i16::from(view.hypo_stacks[identity.suit_index as usize]))
}

pub fn card_value(game: &Game, id: Identity, order: usize) -> i16 {
    value_for(game, &game.players[game.state.seat], id, order)
}

pub fn not_selfish(game: &Game, focus: usize, seat: usize) -> bool {
    let s = &game.state;
    let Some(id) = s.deck[focus].identity else {
        return false;
    };
    let suit = id.suit_index as usize;
    (s.stacks[suit] + 1..=game.common.hypo_stacks[suit]).all(|rank| {
        !s.hands[seat].iter().any(|&o| {
            game.players[s.seat].identity(s, o, true, false) == Some(Identity { rank, ..id })
        })
    })
}

pub fn loaded(game: &Game, seat: usize) -> bool {
    game.state.hands[seat]
        .iter()
        .any(|&o| game.common.playable(&game.state, o) || game.common.trash(&game.state, o))
}

/// H-Group's thinksPlayables({assume:false}) for planning another
/// player's turn. A merely speculative finesse does not oblige that giver.
pub(super) fn certain_play(
    game: &Game,
    state: &crate::model::State,
    view: &super::elimination::View,
    seat: usize,
    order: usize,
) -> bool {
    if !view.playable(state, order) {
        return false;
    }
    let t = &view.thoughts[order];
    if t.assume_playable && t.possible.iter().any(|id| state.is_playable(id)) {
        return true;
    }
    let known = |ids: IdentitySet| {
        ids.iter()
            .all(|i| state.is_playable(i) || state.is_basic_trash(i))
            && ids.iter().any(|i| state.is_playable(i))
    };
    known(t.possible)
        || t.focused && t.info_lock.is_some_and(known) && !game.connections.waiting_on_focus(order)
        || (!t.uncertain || seat == state.seat)
            && !game
                .connections
                .conflicts_with_play(state, seat, order, t.possible)
}

pub fn locked_discard(game: &Game, hand: &[usize]) -> usize {
    let mut best = hand[0];
    let mut best_crit = 2.0;
    let mut best_distance = i32::MIN;
    for &o in hand {
        let poss = game.common_possibilities(o);
        if poss.is_empty() {
            continue;
        }
        let critical =
            poss.iter().filter(|&id| game.state.is_critical(id)).count() as f64 / poss.len() as f64;
        let distance = poss
            .iter()
            .map(|id| {
                let d = i32::from(id.rank) * (if critical == 1.0 { 6 } else { 1 })
                    - i32::from(game.common.hypo_stacks[usize::from(id.suit_index)]);
                if d < 0 {
                    5
                } else {
                    d
                }
            })
            .sum();
        if critical < best_crit || critical == best_crit && distance > best_distance {
            (best, best_crit, best_distance) = (o, critical, distance)
        }
    }
    best
}

/// H14 interprets the index among privately unambiguous or duplicated trash
/// in physical hand order as a seat distance for a trash order chop move.
pub fn ordered_trash(game: &Game, seat: usize) -> Vec<usize> {
    let s = &game.state;
    let common = &game.common;
    let hand = &s.hands[seat];
    hand.iter()
        .copied()
        .filter(|&order| {
            let t = &common.thoughts[order];
            let possibilities = if t.uncertain {
                t.possible
            } else {
                t.possibilities()
            };
            t.trash
                || possibilities.iter().all(|id| {
                    s.is_basic_trash(id)
                        || !common.links.iter().any(|link| link.orders.contains(&order))
                            && hand.iter().copied().any(|other| {
                                let card = &s.deck[other];
                                let thought = &common.thoughts[other];
                                other != order
                                    && common.identity(s, other, true, false) == Some(id)
                                    && card.identity.is_none_or(|face| face == id)
                                    && (card.clued
                                        || (thought.finesse.is_some() || thought.called_to_play)
                                            && !thought.uncertain)
                            })
                })
        })
        .collect()
}

pub fn order_chop_move(game: &Game, playable: &[usize]) -> Option<usize> {
    let s = &game.state;
    let ones = ordered_ones(game, playable);
    if game.level < 4 || ones.len() < 2 {
        return None;
    }
    let mut value = -0.1;
    let mut best = None;
    for (offset, &order) in ones.iter().enumerate().skip(1) {
        let seat = (s.seat + offset) % s.player_count();
        if seat == s.seat {
            continue;
        }
        let Some(chop) = game.chop(seat) else {
            continue;
        };
        let Some(id) = s.deck[chop].identity else {
            continue;
        };
        // A visible duplicate can have zero value while still being unsaved.
        // Moving between two such chops is a valid, neutral order chop move.
        if s.is_basic_trash(id)
            || saved_elsewhere(game, &game.players[s.seat], id, chop)
            || s.is_playable(id) && s.clue_tokens > 0
        {
            continue;
        }
        let next = s.hands[seat].iter().rev().copied().find(|&n| {
            n != chop
                && !s.deck[n].clued
                && !game.thoughts[n].chop_moved
                && game.thoughts[n].finesse.is_none()
        });
        let next_value = next
            .and_then(|n| s.deck[n].identity.map(|id| card_value(game, id, n)))
            .unwrap_or(if loaded(game, seat) { 0 } else { 4 });
        let gain = f64::from(card_value(game, id, chop) - next_value);
        if gain > value {
            value = gain;
            best = Some(order)
        }
    }
    best
}

pub fn last_turn_play(game: &Game, playable: &[usize], turns: usize) -> Option<usize> {
    let s = &game.state;
    let mut best = None;
    let mut best_count = 0;
    for &o in playable {
        let Some(id) = game.possibilities(o).only() else {
            continue;
        };
        let mut rank = id.rank;
        for offset in 1..turns {
            let seat = (s.seat + offset) % s.player_count();
            let known: IdentitySet = s.hands[seat]
                .iter()
                .filter_map(|&n| game.player_possibilities(seat, n).only())
                .collect();
            let connector = Identity {
                suit_index: id.suit_index,
                rank: rank + 1,
            };
            if known.contains(connector) && (rank > id.rank || !known.contains(id)) {
                rank += 1
            }
        }
        let count = rank - id.rank;
        if count > best_count {
            best = Some(o);
            best_count = count
        }
    }
    best.or_else(|| {
        playable
            .iter()
            .copied()
            .find(|&o| game.possibilities(o).iter().all(|id| id.rank == 5))
    })
    .or_else(|| {
        playable
            .iter()
            .copied()
            .find(|&o| game.possibilities(o).iter().all(|id| s.is_critical(id)))
    })
    .or_else(|| playable.first().copied())
}

// Adapted from Will-Bot 1.12.0 H-Group action-helper.js and take-action.js.
use super::{beliefs::Game, chop_moves::ordered_ones};
use crate::model::{Identity, IdentitySet};

pub fn card_value(game: &Game, identity: Identity, order: usize) -> i16 {
    let state = &game.state;
    let duplicated = state.hands.iter().flatten().any(|&o| {
        o != order
            && state.deck[o]
                .identity
                .or_else(|| game.possibilities(o).only())
                == Some(identity)
    });
    if state.is_basic_trash(identity) || duplicated {
        return 0;
    }
    if state.is_critical(identity) {
        return 5;
    }
    if identity.rank == 2 && !duplicated {
        return 4;
    }
    5 - (i16::from(identity.rank)
        - i16::from(game.players[state.seat].hypo_stacks[usize::from(identity.suit_index)]))
}

pub fn loaded(game: &Game, seat: usize) -> bool {
    game.state.hands[seat]
        .iter()
        .any(|&o| game.common.playable(&game.state, o) || game.common.trash(&game.state, o))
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
                    - i32::from(game.state.stacks[usize::from(id.suit_index)]);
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
        if card_value(game, id, chop) == 0 || s.is_playable(id) && s.clue_tokens > 0 {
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

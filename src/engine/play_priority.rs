//! Own-hand play and discard lists in H-Group's action order. Adapted from
//! action-helper.js / take-action.js in Will-Bot 1.12.0. SPDX-License-Identifier: GPL-3.0-only
use super::{
    beliefs::{Game, Thought},
    chop_moves::{ordered_ones, ordered_ones_before_clue},
    play_order::order_chop_move,
};
use crate::model::{Clue, Identity};

pub(super) struct Plays {
    /// Physical hand order (newest first), including plays not promoted into a priority bucket.
    pub playable: Vec<usize>,
    pub trash: Vec<usize>,
    pub sarcastic: Vec<usize>,
    pub buckets: [Vec<usize>; 6],
    pub best: Option<usize>,
    pub priority: Option<usize>,
}

fn unknown_one(game: &Game, order: usize) -> bool {
    let clues = &game.state.deck[order].clues;
    !clues.is_empty() && clues.iter().all(|c| c.clue == Clue { kind: 1, value: 1 })
}

fn blind(t: &Thought) -> bool {
    t.finesse.is_some() || t.called_to_play
}

fn has_older_layer(game: &Game, order: usize) -> bool {
    let Some(new_turn) = game.common.thoughts[order].finesse else {
        return false;
    };
    let hand = &game.state.hands[game.state.seat];
    hand.iter().enumerate().any(|(i, &other)| {
        let t = &game.common.thoughts[other];
        !game.state.deck[other].clued
            && hand[i + 1..]
                .iter()
                .any(|&right| !game.state.deck[right].clued)
            && blind(t)
            && t.finesse.is_some_and(|older| older < new_turn)
    })
}

fn buckets_for(game: &Game, playable: &[usize]) -> [Vec<usize>; 6] {
    let s = &game.state;
    let me = &game.players[s.seat];
    let mut groups: [Vec<usize>; 6] = Default::default();
    let mut min_rank = 5;
    for &order in playable {
        let t = &me.thoughts[order];
        if blind(t) || game.connections.requires_finesse_play(order) {
            groups[usize::from(s.player_count() == 2)].push(order);
            continue;
        }
        if t.chop_moved && !s.deck[order].clued && t.possible.iter().any(|id| !s.is_playable(id)) {
            if s.strikes < 2 {
                groups[5].push(order);
            }
            continue;
        }
        let possibilities = t.possibilities();
        let mut group = 1;
        for id in possibilities.iter() {
            let needed = Identity {
                suit_index: id.suit_index,
                rank: id.rank + 1,
            };
            let first = (1..=s.player_count())
                .map(|i| (s.seat + i) % s.player_count())
                .find(|&seat| {
                    s.hands[seat]
                        .iter()
                        .any(|&o| me.identity(s, o, true, false) == Some(needed))
                });
            match first {
                Some(seat) if seat == s.seat => group = 2,
                Some(_) => (),
                None => {
                    group = 3;
                    break;
                }
            }
        }
        if group < 3 {
            groups[group].push(order);
            continue;
        }
        let rank = possibilities.iter().map(|id| id.rank).min().unwrap_or(5);
        if rank == 5 {
            groups[3].push(order);
        } else if possibilities.len() > 1 {
            groups[4].push(order);
        } else if rank <= min_rank {
            // The JS unshifts each new low, including ties. Higher ranks seen
            // after the minimum are absent from this bucket.
            groups[5].insert(0, order);
            min_rank = rank;
        }
    }
    groups[0].sort_by_key(|&o| {
        let t = &me.thoughts[o];
        (!blind(t), s.deck[o].clued, t.hidden, t.finesse)
    });
    groups
}

pub(super) fn rank(game: &Game) -> Plays {
    let state = &game.state;
    let me = &game.players[state.seat];
    let hand = &state.hands[state.seat];
    let all: Vec<_> = hand
        .iter()
        .copied()
        .filter(|&o| me.playable(state, o))
        .collect();
    let mut trash: Vec<_> = hand
        .iter()
        .copied()
        .filter(|&o| {
            let t = &game.common.thoughts[o];
            (t.touched(state.deck[o].clued) || t.chop_moved) && me.trash(state, o)
        })
        .collect();
    let mut sarcastic = Vec::new();
    let mut playable = Vec::new();
    let mut playable_trash = Vec::new();
    for &order in &all {
        if !trash.contains(&order) {
            playable.push(order);
            continue;
        }
        let Some(id) = me.identity(state, order, true, false) else {
            continue;
        };
        let matching = |&o: &usize| o != order && me.identity(state, o, true, false) == Some(id);
        if state.pace() > 0 && game.level >= 3 && !all.iter().any(matching) {
            sarcastic.push(order);
        }
        if unknown_one(game, order) || !all.iter().any(|&o| o > order && matching(&o)) {
            playable.push(order);
            playable_trash.push(order);
        }
    }
    trash.retain(|o| !sarcastic.contains(o) && !playable_trash.contains(o));

    let mut buckets = buckets_for(game, &playable);
    let mut priority = buckets.iter().position(|v| !v.is_empty());
    let mut best = priority.map(|p| buckets[p][0]);
    if let Some(p) = priority {
        if p == 0 && game.level >= 5 {
            buckets[0].retain(|&o| !has_older_layer(game, o));
            priority = buckets.iter().position(|v| !v.is_empty());
            best = priority.map(|i| buckets[i][0]);
        } else if p != 0 && buckets[p].iter().any(|&o| unknown_one(game, o)) {
            let ones = ordered_ones(game, &playable);
            if game.level >= 4 && !ones.is_empty() {
                if let Some(ocm) = order_chop_move(game, &playable) {
                    best = Some(ocm);
                    priority = Some(2);
                } else {
                    best = Some(ones[0]);
                }
            } else {
                let clued: Vec<_> = buckets[p]
                    .iter()
                    .copied()
                    .filter(|&o| unknown_one(game, o))
                    .collect();
                best = ordered_ones_before_clue(game, &clued).first().copied();
            }
        }
    }
    Plays {
        playable,
        trash,
        sarcastic,
        buckets,
        best,
        priority,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Event, IdentitySet, Observation, Variant};

    fn deal() -> Game {
        let hands = [
            [(-1, -1); 5],
            [(4, 5), (0, 1), (1, 2), (2, 2), (0, 1)],
            [(3, 5), (4, 2), (2, 3), (4, 3), (3, 1)],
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
            level: 5,
            player_count: 3,
            hand_size: 5,
            seat: 0,
            events,
        })
        .unwrap()
    }

    #[test]
    fn known_unconnected_ties_prefer_oldest_and_preserve_filtered_hand_order() {
        let mut game = deal();
        for (o, suit) in [(0, 0), (1, 3)] {
            game.players[0].thoughts[o].inferred = IdentitySet::singleton(Identity {
                suit_index: suit,
                rank: 1,
            });
        }
        let choices = rank(&game);
        assert_eq!(choices.playable, vec![1, 0]);
        assert_eq!(choices.buckets[5], vec![0, 1]);
        assert_eq!((choices.best, choices.priority), (Some(0), Some(5)));
    }

    #[test]
    fn an_unknown_chop_move_is_removed_from_priority_on_two_strikes() {
        let mut game = deal();
        game.players[0].thoughts[0].chop_moved = true;
        game.players[0].thoughts[0].inferred = IdentitySet::singleton(Identity {
            suit_index: 3,
            rank: 1,
        });
        assert_eq!(rank(&game).best, Some(0));
        game.state.strikes = 2;
        let choices = rank(&game);
        assert_eq!(choices.playable, vec![0]);
        assert!(choices.best.is_none());
    }
}

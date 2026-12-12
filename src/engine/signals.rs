// Ported from Will-Bot 1.12.0. H-Group convention discard selection.
use super::{
    beliefs::Game,
    play_order::{card_value, loaded},
};
use crate::model::{Action, Identity};

fn sarcastic_targets(game: &Game, seat: usize, id: Identity) -> Vec<usize> {
    let s = &game.state;
    let known: Vec<_> = s.hands[seat]
        .iter()
        .copied()
        .filter(|&o| game.common_possibilities(o).only() == Some(id))
        .collect();
    if !known.is_empty() {
        return known;
    }
    s.hands[seat]
        .iter()
        .copied()
        .filter(|&o| {
            let thought = &game.common.thoughts[o];
            (s.deck[o].clued || thought.finesse.is_some())
                && thought.possible.contains(id)
                && thought.inferred.only().is_none_or(|i| i.rank >= id.rank)
                && thought.info_lock.is_none_or(|ids| ids.contains(id))
        })
        .collect()
}

pub fn sarcastic(game: &Game, playables: &[usize]) -> Option<(Action, &'static str)> {
    let s = &game.state;
    if game.level < 3 || s.clue_tokens == 8 || s.pace() <= 0 {
        return None;
    }
    for &o in playables {
        if !(s.deck[o].clued || game.level >= 10) || !game.trash(o) {
            continue;
        }
        let Some(id) = game.possibilities(o).only() else {
            continue;
        };
        if playables
            .iter()
            .any(|&p| p != o && game.possibilities(p).only() == Some(id))
        {
            continue;
        }
        let dupes: Vec<_> = s
            .hands
            .iter()
            .enumerate()
            .filter(|(seat, _)| *seat != s.seat)
            .flat_map(|(seat, h)| {
                h.iter()
                    .copied()
                    .filter(move |&n| s.deck[n].identity == Some(id))
                    .map(move |n| &game.players[seat].thoughts[n])
            })
            .collect();
        let redundant = |i| i == id || s.is_basic_trash(i);
        if !dupes.iter().all(|c| c.inferred.iter().all(redundant)) {
            return Some(if dupes.iter().all(|c| c.possible.iter().all(redundant)) {
                (Action::play(o), "duplicate-play")
            } else {
                (Action::discard(o), "sarcastic-discard")
            });
        }
    }
    None
}

pub fn special(game: &Game, baton: bool) -> Option<Action> {
    let s = &game.state;
    if game.level < 10 || s.pace() < 2 * s.player_count() as i32 || s.clue_tokens == 8 {
        return None;
    }
    for (seat, h) in s.hands.iter().enumerate() {
        if seat == s.seat
            || game
                .chop(seat)
                .and_then(|o| s.deck[o].identity.map(|id| card_value(game, id, o)))
                == Some(0)
        {
            continue;
        }
        if baton && h.iter().filter(|&&o| !s.deck[o].clued).count() <= 2 {
            continue;
        }
        for &n in h.iter().filter(|&&o| {
            !s.deck[o].clued
                && game.common.thoughts[o].finesse.is_none()
                && !game.common.thoughts[o].chop_moved
        }) {
            let id = s.deck[n].identity?;
            if !baton && !s.is_playable(id) {
                break;
            }
            let targets = sarcastic_targets(game, seat, id);
            let valid = if baton {
                targets.is_empty() && !s.is_basic_trash(id) && !s.is_playable(id)
            } else {
                targets
                    .iter()
                    .all(|&o| s.deck[o].identity.is_some_and(|id| s.is_playable(id)))
            };
            if valid {
                if let Some(&o) = s.hands[s.seat].iter().find(|&&o| {
                    game.possibilities(o).only() == Some(id)
                        && (if baton {
                            s.deck[o].clued
                        } else {
                            game.common.playable(s, o)
                        })
                }) {
                    return Some(Action::discard(o));
                }
            }
            if baton {
                break;
            }
        }
    }
    None
}

pub fn shout(game: &Game, has_play: bool, trash: Option<usize>) -> Option<Action> {
    let s = &game.state;
    let next = s.next_player(s.seat);
    if game.level < 7 || s.clue_tokens > 2 || !has_play || loaded(game, next) {
        return None;
    }
    let old = game.chop(next)?;
    if card_value(game, s.deck[old].identity?, old) < 1 {
        return None;
    }
    let new = s.hands[next].iter().rev().copied().find(|&o| {
        o != old
            && !s.deck[o].clued
            && !game.thoughts[o].chop_moved
            && game.thoughts[o].finesse.is_none()
    })?;
    if card_value(game, s.deck[new].identity?, new) == 0 {
        trash.map(Action::discard)
    } else {
        None
    }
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
                    && me.hypo_stacks[id.suit_index as usize] + 1 == id.rank
                    && me.hypo_plays & (1 << o) == 0
                    && !s.hands[seat].iter().any(|&n| {
                        me.hypo_plays & (1 << n) != 0
                            && s.deck[n].identity.is_some_and(|before| {
                                before.suit_index == id.suit_index && before.rank < id.rank
                            })
                    })
            })
        })
    };
    for d in 1..s.player_count() {
        let target = (s.seat + d) % s.player_count();
        for (slot, &o) in s.hands[s.seat].iter().enumerate() {
            if !game.thoughts[o].possible.iter().all(|id| {
                s.is_basic_trash(id)
                    || s.hands.iter().flatten().any(|&p| {
                        p != o
                            && s.deck[p].identity.or_else(|| game.possibilities(p).only())
                                == Some(id)
                    })
            }) || !valid_target(target, slot)
            {
                continue;
            }
            // Upstream scans the subsequent hands using its distance as slot.
            let double =
                (d + 1..s.player_count()).any(|j| valid_target((s.seat + j) % s.player_count(), j));
            let misplay = o == expected || double && s.strikes < 2;
            if misplay && s.strikes < 2 {
                return Some(Action::play(o));
            }
            if !misplay && s.clue_tokens < 8 {
                return Some(Action::discard(o));
            }
        }
    }
    None
}

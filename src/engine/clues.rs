// Adapted from Will-Bot 1.12.0, basics/clue-result and H-Group clue finder.
use super::{beliefs::Game, play_order::card_value};
use crate::model::{Action, Clue, Event};

#[derive(serde::Serialize)]
pub struct Candidate {
    pub action: Action,
    pub safe: bool,
    pub discard_value: i16,
    pub stall: Option<u8>,
    pub tempo_chop: bool,
    pub next_chop_value: i16,
    pub value: f64,
    pub play: bool,
    pub save: bool,
    pub finesse: bool,
    pub involved: u8,
    pub focus: usize,
    pub bad: usize,
    pub stall_five: bool,
    pub fix: bool,
    pub trash_fix: bool,
    pub urgent_fix: bool,
}
pub fn evaluate(game: &Game, target: usize, clue: Clue) -> Option<Candidate> {
    let s = &game.state;
    let list = s.touched(target, clue);
    let focus = game.focus(target, &list)?;
    let actual = s.deck[focus].identity?;
    let giver = s.current_player;
    if giver != s.seat
        && s.hands[s.seat].iter().any(|&o| {
            game.thoughts[o].touched(s.deck[o].clued) && game.thoughts[o].inferred.contains(actual)
        })
    {
        return None;
    }
    if !s.in_endgame()
        && (game.players[giver].thoughts[focus].finesse.is_some()
            || (giver == s.seat
                && game.players[giver]
                    .links
                    .iter()
                    .any(|l| l.identities.contains(actual))))
    {
        return None;
    }

    let mut after = game.clone();
    after
        .apply(&Event::Clue {
            giver: s.current_player,
            target,
            clue,
            list: list.clone(),
        })
        .ok()?;
    let (safe, discard) = if s.current_player == s.seat {
        super::clue_safety::evaluate(game, &after, s.current_player)
    } else {
        (true, None)
    };
    let discard_value = discard
        .filter(|&o| o != 0)
        .and_then(|o| s.deck[o].identity.map(|id| card_value(game, id, o)))
        .unwrap_or(0);
    if giver == s.seat {
        after
            .apply(&Event::Turn {
                num: s.turn,
                current_player_index: s.next_player(giver),
            })
            .ok()?;
    }
    let before_plays = if s.current_player == s.seat {
        game.players[s.seat].hypo_plays
    } else {
        game.common.hypo_plays
    };
    let gains = after.common.hypo_plays & !before_plays;
    let mut involved = 0u8;
    let mut finesses = 0;
    let mut playables = 0;
    for &o in s.hands.iter().flatten() {
        let has = |mask: u64| mask & (1 << o) != 0;
        if !has(gains) {
            continue;
        }
        if s.deck[o].identity.is_some_and(|id| {
            s.hands
                .iter()
                .flatten()
                .any(|&p| before_plays & (1 << p) != 0 && s.deck[p].identity == Some(id))
        }) {
            continue;
        }
        involved |= 1 << s.deck[o].owner;
        playables += 1;
        if after.thoughts[o].finesse.is_some() && game.thoughts[o].finesse.is_none() {
            finesses += 1
        }
    }
    let mut new_touched = 0;
    let mut precision = 0;
    let mut fill = 0;
    let mut bad = 0;
    let mut cm_dupe = 0;
    let mut fix = false;
    let mut urgent_fix = false;
    let mut trash_fix = false;
    for &o in &s.hands[target] {
        let card = &s.deck[o];
        let id = card.identity?;
        let old = &game.common.thoughts[o];
        let new = &after.common.thoughts[o];
        if card.clued
            && list.contains(&o)
            && new.possible.len() < old.possible.len()
            && new.inferred.contains(id)
        {
            fill += 1
        }
        let before = &game.players[giver].thoughts[o];
        let duplicated = card.clued
            && before.inferred.len() > 1
            && s.hands.iter().flatten().any(|&p| {
                p != o
                    && s.deck[p].identity == Some(id)
                    && game.common.thoughts[p].touched(s.deck[p].clued)
            });
        if game.level >= 3
            && !before.chop_moved
            && before.possible.len() > 1
            && !before.inferred.is_empty()
            && before.possible.iter().any(|i| !s.is_basic_trash(i))
            && !s.hands[giver]
                .iter()
                .any(|&n| game.player_possibilities(giver, n).only() == Some(id))
        {
            let wrong = !before.inferred.contains(id) && !s.is_playable(id);
            let fixed = if wrong {
                if s.is_basic_trash(id) {
                    after.common.trash(&after.state, o)
                } else {
                    new.possible.iter().all(|i| !s.is_playable(i))
                }
            } else {
                duplicated && new.possible.len() == 1 && after.common.trash(&after.state, o)
            };
            if fixed {
                fix = true;
                trash_fix |= after.common.trash(&after.state, o);
                urgent_fix |= before.inferred.iter().all(|i| {
                    s.is_playable(i)
                        || i.rank > 1
                            && s.stacks[i.suit_index as usize] + 2 == i.rank
                            && s.hands[giver].iter().any(|&n| {
                                game.player_possibilities(giver, n).only()
                                    == Some(crate::model::Identity {
                                        rank: i.rank - 1,
                                        ..i
                                    })
                            })
                });
            }
        }
        if card.clued || !list.contains(&o) {
            continue;
        }
        let useful = !after.common.trash(&after.state, o);
        if !useful {
            continue;
        }
        if new.possible.len() < old.possible.len() && old.finesse.is_none() {
            new_touched += 1;
            precision += new.inferred.len();
        }
        let duplicate = s.hands.iter().flatten().copied().any(|p| {
            p != o
                && s.deck[p].identity == Some(id)
                && (s.deck[p].owner != target || p < o)
                && (s.deck[p].clued || after.thoughts[p].finesse.is_some() || list.contains(&p))
        });
        if s.is_basic_trash(id) || duplicate {
            bad += 1
        } else if s
            .hands
            .iter()
            .flatten()
            .copied()
            .any(|p| p != o && s.deck[p].identity == Some(id) && game.thoughts[p].chop_moved)
        {
            cm_dupe += 1
        }
    }
    let chop = game.chop(target);
    let moved = chop.is_some_and(|o| after.thoughts[o].chop_moved && !game.thoughts[o].chop_moved);
    let unique = !s.hands.iter().flatten().any(|&o| {
        o != focus
            && s.deck[o].identity == Some(actual)
            && !(clue == Clue { kind: 1, value: 2 } && game.chop(s.deck[o].owner) == Some(o))
    });
    let direct_save = chop == Some(focus)
        && (s.is_critical(actual) && (actual.rank != 5 || clue.kind == 1)
            || actual.rank == 2 && clue.kind == 1 && !s.is_basic_trash(actual))
        && unique;
    let stall_five =
        clue == Clue { kind: 1, value: 5 } && !direct_save && !s.deck[focus].clued && !moved;
    let touched = if new_touched > 0 {
        0.51 + 0.1 * (new_touched - 1) as f64
            + (1000.0 / (precision as f64 + 10.0)).round() / 1000.0
    } else {
        0.0
    };
    let dupe_scores = (0..s.player_count())
        .map(|seat| {
            if seat == target {
                return usize::MAX;
            }
            list.iter()
                .copied()
                .filter(|&o| !s.deck[o].clued)
                .map(|o| {
                    let id = s.deck[o].identity.unwrap();
                    if s.is_basic_trash(id) {
                        return 0;
                    }
                    s.hands[seat]
                        .iter()
                        .filter(|&&n| {
                            s.deck[n].clued
                                && game.players[seat].thoughts[n].inferred.len() > 1
                                && game.players[seat].thoughts[n].inferred.contains(id)
                        })
                        .count()
                })
                .sum()
        })
        .collect::<Vec<_>>();
    let avoidable_dupe = dupe_scores[s.current_player] - dupe_scores.iter().min().unwrap();
    let value = 0.5 * (playables + finesses) as f64 + touched + 0.01 * fill as f64
        - bad as f64
        - 0.1 * (cm_dupe + avoidable_dupe) as f64;
    let focused_ok = after.common.thoughts[focus].inferred.contains(actual);
    let invalid_secondary = s.hands[target].iter().copied().any(|o| {
        if o == focus {
            return false;
        }
        let old = &game.common.thoughts[o];
        let new = &after.common.thoughts[o];
        let id = s.deck[o].identity.unwrap();
        if new.chop_moved
            || old.reset
            || !old.inferred.contains(id)
            || after.common.trash(&after.state, o)
            || new.possible.len() == 1
        {
            return false;
        }
        new.reset
            || (old.focused
                && !new.inferred.contains(id)
                && new
                    .inferred
                    .iter()
                    .all(|i| i.rank <= after.common.hypo_stacks[i.suit_index as usize] + 1))
    });
    let play = safe
        && focused_ok
        && !invalid_secondary
        && playables > 0
        && !stall_five
        && !(bad > 0 && bad == new_touched);
    let stall = if stall_five {
        Some(0)
    } else if new_touched == 0 && playables > 0 && value < 1.0 {
        Some(1)
    } else if new_touched == 0 && fill > 0 {
        Some(2)
    } else if !play && chop == Some(focus) && !direct_save {
        Some(3)
    } else if !play && new_touched > 0 && s.clue_tokens == 8 && !list.contains(&s.hands[target][0])
    {
        Some(4)
    } else if new_touched == 0 && fill == 0 {
        Some(5)
    } else {
        None
    };
    let playable_save = play && chop == Some(focus) && unique && value > 0.0;
    let cm_save = moved
        && chop.is_some_and(|o| {
            s.deck[o]
                .identity
                .is_some_and(|id| card_value(game, id, o) > 0)
        });
    let tempo_chop = moved && list.iter().all(|&o| s.deck[o].clued);
    let next_chop_value = after
        .chop(target)
        .and_then(|o| s.deck[o].identity.map(|id| card_value(game, id, o)))
        .unwrap_or(4);
    Some(Candidate {
        tempo_chop,
        next_chop_value,
        action: Action::clue(target, clue),
        safe,
        discard_value,
        stall,
        value,
        play,
        save: direct_save || cm_save || playable_save,
        finesse: finesses > 0,
        involved,
        focus,
        bad,
        stall_five,
        fix,
        trash_fix,
        urgent_fix,
    })
}

pub fn candidates(game: &Game) -> Vec<Candidate> {
    let mut out = Vec::new();
    if game.state.clue_tokens == 0 {
        return out;
    }
    for target in 0..game.state.player_count() {
        if target == game.state.seat {
            continue;
        }
        for (kind, values) in [(1, 1..6), (0, 0..5)] {
            for value in values {
                if let Some(c) = evaluate(game, target, Clue { kind, value }) {
                    out.push(c)
                }
            }
        }
    }
    if let Some(minimum) = out
        .iter()
        .filter(|c| c.play || c.save || c.stall.is_some())
        .map(|c| c.discard_value)
        .min()
    {
        for c in &mut out {
            c.value -= 0.1 * f64::from(c.discard_value - minimum).powi(2);
        }
    }
    out.sort_by(|a, b| b.value.total_cmp(&a.value));
    out
}

/// During the opening, an otherwise urgent save can wait if its holder has
/// an expected clue for another hand visible from this observation.
pub fn expects_clue(game: &Game, giver: usize) -> bool {
    if !game.early_game || game.state.clue_tokens == 0 || game.state.player_count() == 2 {
        return false;
    }
    let mut turn = game.clone();
    turn.state.current_player = giver;
    for target in 0..turn.state.player_count() {
        if target == giver || target == game.state.seat {
            continue;
        }
        for (kind, values) in [(1, 1..6), (0, 0..5)] {
            for value in values {
                if let Some(c) = evaluate(&turn, target, Clue { kind, value }) {
                    let new = !turn.state.deck[c.focus].clued;
                    if new
                        && (c.play && !c.finesse && c.bad == 0
                            || c.save && !(kind == 1 && value == 2)
                            || c.stall_five && game.level >= 2)
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub fn severity(game: &Game, common: bool) -> u8 {
    let s = &game.state;
    let v = if common {
        &game.common
    } else {
        &game.players[s.seat]
    };
    if s.clue_tokens == 8 && s.turn != 1 {
        return 4;
    }
    if game.chop(s.seat).is_none()
        && !s.hands[s.seat]
            .iter()
            .any(|&o| v.playable(s, o) || v.trash(s, o))
    {
        return 3;
    }
    if matches!(
        game.discard_state,
        Some(super::discard::DiscardState::Scream | super::discard::DiscardState::Shout)
    ) || game.dda.is_some_and(|id| {
        game.chop(s.seat)
            .is_some_and(|o| v.thoughts[o].possible.contains(id))
    }) {
        return 2;
    }
    u8::from(game.early_game)
}

/// Upstream gives five stalls closest to chop first and iterates targets by
/// index. Tempo/fill stalls instead maximize their clue value.
pub fn best_stall<'a>(
    game: &Game,
    clues: &'a [Candidate],
    level: u8,
    play: Option<&'a Candidate>,
) -> Option<&'a Candidate> {
    let s = &game.state;
    let five = clues.iter().filter(|c| c.stall == Some(0)).min_by_key(|c| {
        let target = c.action.target;
        let hand = &s.hands[target];
        let distance = game
            .chop(target)
            .and_then(|o| hand.iter().position(|&n| n == o))
            .map(|chop| {
                hand[..chop]
                    .iter()
                    .rposition(|&n| {
                        !s.deck[n].clued && s.deck[n].identity.is_some_and(|id| id.rank == 5)
                    })
                    .map_or(usize::MAX, |i| {
                        hand[i..chop].iter().filter(|&&o| !s.deck[o].clued).count()
                    })
            })
            .unwrap_or(usize::MAX);
        (distance, target)
    });
    if level == 1 || five.is_some() {
        return five.or(play);
    }
    clues
        .iter()
        .find(|c| c.stall == Some(1))
        .or_else(|| {
            clues
                .iter()
                .find(|c| c.stall.is_some_and(|n| (2..=level).contains(&n)))
        })
        .or(play)
        .or_else(|| {
            clues
                .iter()
                .filter(|c| c.stall == Some(5))
                .min_by_key(|c| (c.action.target, c.action.kind == 2, c.action.value))
        })
}

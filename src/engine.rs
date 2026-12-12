// Independent port of Will-Bot JS 1.12.0. SPDX-License-Identifier: GPL-3.0-only
mod beliefs;
mod chop_moves;
mod clue_safety;
mod clues;
mod connections;
mod discard;
mod elimination;
mod endgame;
mod focus;
mod play_order;
mod rewind;
mod signals;
mod simulation;
mod urgent;

use crate::model::{Action, Identity, Observation};
use beliefs::Game;
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Serialize)]
pub struct Decision {
    pub action: Action,
    pub reason: &'static str,
}

fn select(game: &Game) -> Result<Decision, String> {
    select_budget(game, 30_000)
}
fn select_budget(game: &Game, budget_ms: u64) -> Result<Decision, String> {
    let s = &game.state;
    if s.current_player != s.seat {
        return Err("observation is not for the acting seat".into());
    }
    let players = s.hands.len();
    let next = (s.seat + 1) % players;
    let hand = &s.hands[s.seat];
    if hand.is_empty() || s.ended() || s.legal_actions().is_empty() {
        return Err("no active turn".into());
    }
    let choose = |action, reason| Ok(Decision { action, reason });
    let clues = clues::candidates(game);
    let best_play = clues.iter().find(|c| c.play || (c.save && c.safe));
    let mut playable: Vec<_> = hand.iter().copied().filter(|&o| game.playable(o)).collect();
    let priority = |o: usize| {
        if game.thoughts[o].finesse.is_some() {
            return if players > 2 { 0 } else { 1 };
        }
        let mut p = 1;
        for id in game.possibilities(o).iter() {
            let connector = Identity {
                suit_index: id.suit_index,
                rank: id.rank + 1,
            };
            match (1..=players).map(|d| (s.seat + d) % players).find(|&seat| {
                s.hands[seat].iter().any(|&n| {
                    s.deck[n].identity.or_else(|| game.possibilities(n).only()) == Some(connector)
                })
            }) {
                Some(seat) if seat == s.seat => p = 2,
                Some(_) => (),
                None => {
                    return if game.possibilities(o).iter().all(|i| i.rank == 5) {
                        3
                    } else if game.possibilities(o).len() > 1 {
                        4
                    } else {
                        5
                    }
                }
            }
        }
        p
    };
    playable.sort_by_key(|&o| {
        let p = priority(o);
        let one = game.possibilities(o).iter().all(|id| id.rank == 1);
        let fresh = o >= players * s.hand_size;
        let rank = game
            .possibilities(o)
            .iter()
            .map(|id| id.rank)
            .min()
            .unwrap_or(5);
        (
            p,
            if one {
                !game.thoughts[o].first_chop
            } else {
                false
            },
            if one { !fresh } else { false },
            rank,
            if one && fresh { usize::MAX - o } else { o },
        )
    });
    let candidate = playable.first().copied();
    let ocm = candidate
        .filter(|&o| priority(o) != 0 && game.possibilities(o).iter().all(|id| id.rank == 1))
        .and_then(|_| play_order::order_chop_move(game, &playable));
    let best = ocm.or(candidate);
    let play_priority = |o| if ocm == Some(o) { 2 } else { priority(o) };

    let loaded = |seat| play_order::loaded(game, seat);
    let trash = hand
        .iter()
        .copied()
        .find(|&o| s.deck[o].clued && game.trash(o));
    let discard = trash
        .or_else(|| game.chop(s.seat))
        .unwrap_or_else(|| play_order::locked_discard(game, hand));
    if let Some(o) =
        best.filter(|&o| priority(o) == 0 && !s.deck[o].clued && game.connections.is_bluff(o))
    {
        return choose(Action::play(o), "bluff");
    }
    if game.discard_state == Some(discard::DiscardState::Gen) {
        if let Some(c) = clues
            .iter()
            .find(|c| c.safe && c.save && c.action.target == next)
        {
            return choose(c.action, "generation-save");
        }
    }
    let urgent = urgent::find(game, &clues);
    if let Some(u) = urgent.iter().find(|u| u.tier < 5) {
        return choose(u.action, u.reason);
    }
    if let Some((action, reason)) = urgent::generation(game, best, discard) {
        return choose(action, reason);
    }
    if let Some(action) = endgame::solve(game, budget_ms, &clues) {
        if action.kind >= 2 {
            return choose(
                best_play
                    .or_else(|| clues::best_stall(game, &clues, 4, None))
                    .map_or(action, |c| c.action),
                "endgame-clue",
            );
        }
        return choose(action, "endgame-search");
    }
    if let Some(turns) = s.endgame_turns {
        if let Some(o) = play_order::last_turn_play(game, &playable, turns) {
            return choose(Action::play(o), "last-turn-play");
        }
    }
    if let Some(c) = best_play
        .filter(|c| c.finesse && (c.action.target == next || c.involved & (1 << next) != 0))
    {
        return choose(c.action.clone(), "finesse-clue");
    }
    if let Some(o) = best.filter(|&o| priority(o) == 0) {
        return choose(Action::play(o), "finesse-play");
    }
    if s.cards_left == 0
        && s.strikes < 2
        && game.thoughts[hand[0]]
            .possible
            .iter()
            .any(|id| s.is_playable(id))
    {
        return choose(Action::play(hand[0]), "last-turn-risk");
    }
    if let Some((action, reason)) = signals::sarcastic(game, &playable) {
        return choose(action, reason);
    }
    if let Some(u) = urgent.iter().find(|u| u.tier == 5) {
        return choose(u.action, u.reason);
    }
    if s.clue_tokens <= 1
        && game.chop(next).is_none()
        && !loaded(next)
        && (s.clue_tokens == 0 || best.is_none())
    {
        return choose(Action::discard(discard), "locked-discard");
    }
    if let Some(action) = signals::special(game, false) {
        return choose(action, "gentlemans-discard");
    }
    if let Some(o) = best.filter(|&o| play_priority(o) <= 3) {
        return choose(
            Action::play(o),
            if play_priority(o) == 3 {
                "five"
            } else {
                "priority-play"
            },
        );
    }
    if let Some(action) = signals::special(game, true) {
        return choose(action, "baton-discard");
    }
    if let Some(o) = trash.filter(|_| {
        best.is_none()
            && s.clue_tokens <= 2
            && s.score() as isize + s.cards_left as isize - s.max_score() as isize
                > players as isize
    }) {
        return choose(Action::discard(o), "low-token-trash");
    }
    if let Some(action) = signals::shout(game, best.is_some(), trash) {
        return choose(action, "shout");
    }
    let partner_loaded = s.hands[next]
        .iter()
        .any(|&o| game.players[s.seat].playable(s, o) || game.players[s.seat].trash(s, o));
    let not_selfish = |c: &clues::Candidate| {
        s.deck[c.focus].identity.is_some_and(|id| {
            let suit = id.suit_index as usize;
            (s.stacks[suit] + 1..=game.common.hypo_stacks[suit]).all(|rank| {
                !hand.iter().any(|&o| {
                    game.possibilities(o).only()
                        == Some(Identity {
                            suit_index: id.suit_index,
                            rank,
                        })
                })
            })
        })
    };
    let tempo = clues.iter().find(|c| c.stall == Some(1) && c.safe);
    if game.level >= 6 && players > 2 && s.clue_tokens > 0 {
        if let Some(c) = clues.iter().find(|c| {
            if !c.tempo_chop || !c.safe {
                return false;
            }
            let Some(chop) = game.chop(c.action.target) else {
                return false;
            };
            let Some(id) = s.deck[chop].identity else {
                return false;
            };
            if s.is_playable(id) || play_order::card_value(game, id, chop) == 0 {
                return false;
            }
            c.next_chop_value == 0
        }) {
            return choose(c.action, "tempo-chop");
        }
    }
    if let Some(c) = best_play
        .or(tempo)
        .filter(|c| players == 2 && !partner_loaded && not_selfish(c))
    {
        return choose(
            c.action,
            if c.play {
                "partner-play-clue"
            } else {
                "partner-clue"
            },
        );
    }
    if let Some(o) = best {
        return choose(Action::play(o), "inferred-play");
    }
    let efficient = clues.iter().find(|c| {
        (c.play || (c.save && c.safe))
            && c.value
                >= 1.0
                    - if players == 2 { 0.5 } else { 0.0 }
                    - if s.in_endgame() { 10.0 } else { 0.0 }
    });
    if s.clue_tokens == 1 {
        if let Some(u) = urgent.iter().find(|u| (6..10).contains(&u.tier)) {
            return choose(u.action, u.reason);
        }
    }
    if let Some(c) = efficient {
        return choose(c.action.clone(), "efficient-clue");
    }
    if let Some(u) = urgent.iter().find(|u| (6..10).contains(&u.tier)) {
        return choose(u.action, u.reason);
    }
    if players == 2 {
        if let Some(c) = best_play.or(tempo) {
            return choose(c.action, "two-player-clue");
        }
    }
    if let Some(action) = signals::positional(game, discard) {
        return choose(action, "positional");
    }
    if let Some(o) = trash.filter(|_| !s.in_endgame() && s.clue_tokens < 8) {
        return choose(Action::discard(o), "trash");
    }
    if let Some(u) = urgent.iter().find(|u| u.tier == 10) {
        return choose(u.action, u.reason);
    }
    let void_seats = s
        .hands
        .iter()
        .enumerate()
        .filter(|(seat, h)| {
            *seat != s.seat
                && h.iter()
                    .all(|&o| s.deck[o].identity.is_none_or(|id| s.is_basic_trash(id)))
        })
        .count() as i32;
    let must_stall = s.pace() == void_seats;
    let severity = clues::severity(game, true);
    if s.clue_tokens > 0 && (must_stall || severity > 0 && clues::severity(game, false) > 0) {
        if must_stall {
            let stall = clues.iter().find(|c| c.stall == Some(1)).or_else(|| {
                clues
                    .iter()
                    .filter(|c| {
                        c.stall == Some(5)
                            && s.deck[c.focus].identity.is_some_and(|id| {
                                id.rank <= game.common.hypo_stacks[id.suit_index as usize] + 1
                                    || s.is_basic_trash(id)
                            })
                    })
                    .min_by_key(|c| (c.action.target, c.action.kind == 2, c.action.value))
            });
            let action = stall.map(|c| c.action).or_else(|| {
                s.legal_actions()
                    .into_iter()
                    .find(|a| a.kind >= 2 && a.target == next)
            });
            return match action {
                Some(a) => choose(a, "endgame-stall"),
                None => choose(Action::discard(discard), "no-stall-discard"),
            };
        }
        let stall = clues::best_stall(game, &clues, severity, best_play);
        if let Some(c) = stall {
            return choose(
                c.action,
                if s.clue_tokens == 8 {
                    "full-tokens"
                } else {
                    "stall"
                },
            );
        }
        if s.clue_tokens == 8 {
            for d in 1..players {
                let target = (s.seat + d) % players;
                if let Some(a) = s
                    .legal_actions()
                    .into_iter()
                    .find(|a| a.kind >= 2 && a.target == target)
                {
                    return choose(a, "full-tokens");
                }
            }
        }
    }
    if s.clue_tokens == 8 {
        return choose(Action::play(discard), "forced-play");
    }
    choose(
        Action::discard(discard),
        if trash.is_some() {
            "trash"
        } else if game.chop(s.seat).is_some() {
            "chop"
        } else {
            "least-critical"
        },
    )
}

pub fn decide_json(input: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let op = value
        .get("op")
        .and_then(Value::as_str)
        .unwrap_or("decide")
        .to_owned();
    let obs: Observation = serde_json::from_value(
        value
            .get("observation")
            .cloned()
            .unwrap_or_else(|| value.clone()),
    )
    .map_err(|e| e.to_string())?;
    if op == "simulate" {
        let deck = serde_json::from_value::<Vec<Identity>>(
            value.get("deck").cloned().ok_or("missing sampled deck")?,
        )
        .map_err(|e| e.to_string())?;
        let first = serde_json::from_value::<Option<Action>>(
            value.get("firstAction").cloned().unwrap_or(Value::Null),
        )
        .map_err(|e| e.to_string())?;
        return Ok(json!({"score":simulation::simulate(&obs,&deck,first)?}).to_string());
    }
    if op == "sample" {
        let seed = value
            .get("seed")
            .and_then(Value::as_u64)
            .ok_or("missing integer seed")?;
        return Ok(json!({"deck":simulation::sample(&obs,seed)?}).to_string());
    }
    let game = Game::replay(&obs)?;
    let reply = match op.as_str() {
        "decide" => serde_json::to_value(select(&game)?).map_err(|e| e.to_string())?,
        "candidates" => {
            let mut actions = vec![select(&game)?.action];
            for c in clues::candidates(&game) {
                if (c.play || (c.save && c.safe)) && !actions.contains(&c.action) {
                    actions.push(c.action);
                }
            }
            for &o in &game.state.hands[game.state.seat] {
                if game.playable(o) && !actions.contains(&Action::play(o)) {
                    actions.push(Action::play(o));
                }
            }
            if game.state.clue_tokens < 8 {
                if let Some(o) = game.chop(game.state.seat) {
                    if !actions.contains(&Action::discard(o)) {
                        actions.push(Action::discard(o));
                    }
                }
            }
            actions.truncate(10);
            json!({"actions":actions})
        }
        "inspect-clues" => json!({"clues":clues::candidates(&game)}),
        "inspect-conventions" => {
            json!({"chopMoved":game.state.deck.iter().filter(|c| game.state.hands[c.owner].contains(&c.order) && game.common.thoughts[c.order].chop_moved).map(|c|c.order).collect::<Vec<_>>()})
        }
        "inspect" => {
            let mut orders: Vec<_> = game.state.hands.iter().flatten().copied().collect();
            orders.sort_unstable();
            json!({"beliefs":orders.into_iter().map(|o|json!({"order":o,"possible":game.thoughts[o].possible.0,"inferred":game.thoughts[o].inferred.0})).collect::<Vec<_>>()})
        }
        _ => return Err(format!("unknown operation {op}")),
    };
    Ok(reply.to_string())
}

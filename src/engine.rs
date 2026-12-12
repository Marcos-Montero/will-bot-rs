// Independent port of Will-Bot JS 1.12.0. SPDX-License-Identifier: GPL-3.0-only
mod beliefs;
mod clues;
mod connections;
mod endgame;
mod simulation;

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
    let best_play = clues.iter().find(|c| c.play);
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
    let best = playable.first().copied();
    let loaded = |seat: usize| {
        s.hands[seat]
            .iter()
            .any(|&o| game.playable(o) || game.trash(o))
    };
    if !loaded(next) {
        if let Some(save) = clues.iter().find(|c| c.save && c.action.target == next) {
            if let Some(play) = best_play.filter(|c| c.action.target == next) {
                return choose(play.action.clone(), "alternative-save");
            }
            return choose(save.action.clone(), "save");
        }
    }
    if let Some(action) = endgame::solve(game, budget_ms, &clues) {
        if action.kind >= 2 {
            return choose(best_play.map_or(action, |c| c.action), "endgame-clue");
        }
        return choose(action, "endgame-search");
    }
    if s.endgame_turns.is_some() {
        if let Some(o) = best {
            return choose(Action::play(o), "last-turn-play");
        }
    }
    if let Some(c) = best_play.filter(|c| c.finesse && players > 2) {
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
    let trash = hand
        .iter()
        .copied()
        .find(|&o| s.deck[o].clued && game.trash(o));
    let discard = trash
        .or_else(|| game.chop(s.seat))
        .unwrap_or(*hand.last().unwrap());
    if s.clue_tokens <= 1
        && game.chop(next).is_none()
        && !loaded(next)
        && (s.clue_tokens == 0 || best.is_none())
    {
        return choose(Action::discard(discard), "locked-discard");
    }
    if let Some(o) = best.filter(|&o| priority(o) <= 3) {
        return choose(
            Action::play(o),
            if priority(o) == 3 {
                "five"
            } else {
                "priority-play"
            },
        );
    }
    if let Some(o) = trash.filter(|_| {
        best.is_none()
            && s.clue_tokens <= 2
            && s.score() as isize + s.cards_left as isize - s.max_score() as isize
                > players as isize
    }) {
        return choose(Action::discard(o), "low-token-trash");
    }
    if let Some(c) = best_play.filter(|_| players == 2 && !loaded(next)) {
        return choose(c.action.clone(), "partner-play-clue");
    }
    if let Some(o) = best {
        return choose(Action::play(o), "inferred-play");
    }
    if let Some(c) = best_play.filter(|c| c.value >= if players == 2 { 0.5 } else { 1.0 }) {
        return choose(c.action.clone(), "efficient-clue");
    }
    if let Some(c) = clues.iter().find(|c| c.save) {
        return choose(c.action.clone(), "early-save");
    }
    if s.clue_tokens == 8
        || (s.clue_tokens > 0 && s.deck.iter().all(|c| s.hands[c.owner].contains(&c.order)))
    {
        if let Some(c) = clues
            .iter()
            .find(|c| c.action.kind == 3 && c.action.value == Some(5))
            .or_else(|| {
                if s.clue_tokens == 8 {
                    clues.first()
                } else {
                    None
                }
            })
        {
            return choose(
                c.action.clone(),
                if s.clue_tokens == 8 {
                    "full-tokens"
                } else {
                    "stall"
                },
            );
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
                if (c.play || c.save) && !actions.contains(&c.action) {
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
        "inspect" => {
            let mut orders: Vec<_> = game.state.hands.iter().flatten().copied().collect();
            orders.sort_unstable();
            json!({"beliefs":orders.into_iter().map(|o|json!({"order":o,"possible":game.thoughts[o].possible.0,"inferred":game.thoughts[o].inferred.0})).collect::<Vec<_>>()})
        }
        _ => return Err(format!("unknown operation {op}")),
    };
    Ok(reply.to_string())
}

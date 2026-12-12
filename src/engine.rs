// Independent port of Will-Bot JS 1.12.0. SPDX-License-Identifier: GPL-3.0-only
pub(crate) mod beliefs;
mod chop_moves;
mod clue_intent;
mod clue_safety;
mod clues;
mod connections;
mod discard;
pub(crate) mod elimination;
pub(crate) mod endgame;
#[cfg(feature = "upstream-fixtures")]
pub(crate) mod fixture;
mod fix_clues;
mod focus;
mod gunpowder;
mod play_order;
mod play_priority;
mod playable_connection;
mod rewind;
mod signals;
mod simulation;
mod trash_push;
mod urgent;
mod variant_policy;

use crate::model::{Action, Identity, Observation};
use beliefs::Game;
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Serialize)]
pub struct Decision {
    pub action: Action,
    pub reason: &'static str,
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
    let clues = clues::planning_candidates(game);
    let actionable = |c: &&clues::Candidate| s.clue_tokens > 0 && (c.play || c.save && c.safe);
    let offered = clues.iter().filter(actionable).find(|c| !c.defer);
    let reserved = clues.iter().filter(actionable).find(|c| c.defer);
    let best_play = offered.filter(|c| reserved.is_none_or(|r| c.value > r.value));
    let plays = play_priority::rank(game);
    let playable = &plays.playable;
    let best = plays.best;
    let priority = plays.priority.unwrap_or(usize::MAX);
    let loaded = |seat| play_order::loaded(game, seat);
    let trash = plays.trash.first().copied();
    let chop = game.chop(s.seat);
    let discardable = plays.sarcastic.first().copied().or(trash).or(chop);
    let take_discard = || {
        trash
            .or(chop)
            .unwrap_or_else(|| play_order::locked_discard(game, hand))
    };
    if let Some(o) =
        best.filter(|&o| priority == 0 && !s.deck[o].clued && game.connections.is_bluff(o))
    {
        return choose(Action::play(o), "bluff");
    }
    if let Some(o) = best.filter(|&o| priority == 0 && game.connections.hidden_at_risk(game, o)) {
        return choose(Action::play(o), "hidden-finesse");
    }
    if s.clue_tokens > 0 && game.discard_state == Some(discard::DiscardState::Gen) {
        if let Some(c) = clues
            .iter()
            .find(|c| c.safe && c.save && c.action.target == next)
        {
            return choose(c.action, "generation-save");
        }
    }
    let urgent = urgent::find(
        game,
        &clues,
        &plays,
        best.filter(|&o| priority == 0 && !s.deck[o].clued),
    );
    if let Some(u) = urgent
        .iter()
        .find(|u| u.tier < 5 && (s.clue_tokens > 0 || u.action.kind < 2))
    {
        return choose(u.action, u.reason);
    }
    if let Some((action, reason)) =
        discardable.and_then(|order| urgent::generation(game, best, order))
    {
        return choose(action, reason);
    }
    if let Some(action) = endgame::solve(game, budget_ms, &clues) {
        if action.kind >= 2 {
            return choose(
                best_play
                    .or_else(|| clues::best_stall(&clues, 4, None))
                    .map_or(action, |c| c.action),
                "endgame-clue",
            );
        }
        return choose(action, "endgame-search");
    }
    if let Some(turns) = s.endgame_turns {
        if let Some(o) = play_order::last_turn_play(game, playable, turns) {
            return choose(Action::play(o), "last-turn-play");
        }
    }
    let not_selfish = |c: &clues::Candidate| play_order::not_selfish(game, c.focus, s.seat);
    if let Some(c) = best_play.filter(|c| {
        c.finesse
            && (c.action.target == next || c.finessed_seats & (1 << next) != 0)
            && (priority != 0
                || best.is_none_or(|o| s.deck[o].clued)
                || !s.in_endgame()
                    && game.connections.can_clue_while_finessed(game)
                    && not_selfish(c))
    }) {
        return choose(c.action, "finesse-clue");
    }
    if let Some(o) = best.filter(|o| priority == 0 && !plays.playable_trash.contains(o)) {
        return choose(Action::play(o), "finesse-play");
    }
    if s.cards_left == 0
        && s.strikes < 2
        && game.thoughts[hand[0]]
            .possible
            .iter()
            .any(|id| s.is_playable(id) && !s.is_basic_trash(id))
    {
        return choose(Action::play(hand[0]), "last-turn-risk");
    }
    if let Some((action, reason)) = signals::sarcastic(game, &plays.sarcastic) {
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
        return choose(Action::discard(take_discard()), "locked-discard");
    }
    if let Some(action) = signals::special(game, false) {
        return choose(action, "gentlemans-discard");
    }
    if let Some(o) = best.filter(|_| priority <= 3) {
        return choose(
            Action::play(o),
            if priority == 3 {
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
    let tempo = clues
        .iter()
        .find(|c| s.clue_tokens > 0 && c.stall == Some(1) && c.safe);
    if game.level >= 6 && players > 2 && s.clue_tokens > 0 {
        if let Some(c) = clues.iter().find(|c| {
            if c.stall != Some(1) || !c.safe || c.value <= 0.0 {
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
            if c.gives_play {
                "partner-play-clue"
            } else {
                "partner-clue"
            },
        );
    }
    if let Some(o) = best {
        return choose(Action::play(o), "inferred-play");
    }
    let minimum =
        1.0 - if players == 2 { 0.5 } else { 0.0 } - if s.in_endgame() { 10.0 } else { 0.0 };
    let efficient = best_play.filter(|c| c.value >= minimum);
    if s.clue_tokens == 1 {
        if let Some(u) = urgent.iter().find(|u| (6..10).contains(&u.tier)) {
            return choose(u.action, u.reason);
        }
    }
    if let Some(c) = efficient {
        return choose(c.action, "efficient-clue");
    }
    if let Some(u) = urgent
        .iter()
        .find(|u| s.clue_tokens > 0 && (6..10).contains(&u.tier))
    {
        return choose(u.action, u.reason);
    }
    if players == 2 {
        if let Some(c) = best_play.or(tempo) {
            return choose(c.action, "two-player-clue");
        }
    }
    if let Some(action) = signals::positional(game, discardable.unwrap_or(usize::MAX)) {
        return choose(action, "positional");
    }
    if let Some(o) = trash.filter(|_| !s.in_endgame() && s.clue_tokens < 8) {
        return choose(Action::discard(o), "trash");
    }
    if let Some(u) = urgent.iter().find(|u| s.clue_tokens > 0 && u.tier == 10) {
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
        let valid_play = best_play
            .or(reserved)
            .filter(|c| s.turn == 1 || c.save || !c.bad_focus_dupe);
        if let Some(c) = valid_play.filter(|c| c.value + 0.1 * c.avoidable_dupe as f64 >= minimum) {
            return choose(c.action, "efficient-clue");
        }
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
                None => choose(Action::discard(take_discard()), "no-stall-discard"),
            };
        }
        let stall = clues::best_stall(&clues, severity, valid_play);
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
        return choose(Action::play(discardable.unwrap_or(hand[0])), "forced-play");
    }
    choose(
        Action::discard(take_discard()),
        if trash.is_some() {
            "trash"
        } else if game.chop(s.seat).is_some() {
            "chop"
        } else {
            "least-critical"
        },
    )
}

fn beliefs_json(game: &Game) -> Value {
    let mut orders: Vec<_> = game.state.hands.iter().flatten().copied().collect();
    orders.sort_unstable();
    json!(orders.into_iter().map(|o|json!({"order":o,"possible":game.thoughts[o].possible.0,"inferred":game.thoughts[o].inferred.0})).collect::<Vec<_>>())
}

fn chop_moves_json(game: &Game) -> Value {
    json!(game
        .state
        .deck
        .iter()
        .filter(|c| game.state.hands[c.owner].contains(&c.order)
            && game.common.thoughts[c.order].chop_moved)
        .map(|c| c.order)
        .collect::<Vec<_>>())
}

pub fn decide_json(input: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let op = value
        .get("op")
        .and_then(Value::as_str)
        .unwrap_or("decide")
        .to_owned();
    #[cfg(feature = "upstream-fixtures")]
    if op == "upstream-fixture" {
        return fixture::run(&value);
    }
    let endgame_budget = value
        .get("endgameBudgetMs")
        .map(|v| {
            v.as_u64()
                .ok_or("endgameBudgetMs must be a nonnegative integer")
        })
        .transpose()?;
    let input = value.get("observation").unwrap_or(&value);
    if gunpowder::uses_extension(input) {
        return gunpowder::run(input, &op, &value).map(|result| result.to_string());
    }
    let convention = match input.get("convention") {
        None => "HGroup",
        Some(name) => name.as_str().ok_or("convention must be a string")?,
    };
    if !matches!(convention, "HGroup" | "RefSieve" | "PlayfulSieve") {
        return Err(format!("unknown convention {convention}"));
    }
    let mut obs: Observation = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
    if convention == "PlayfulSieve" && obs.player_count != 2 {
        return Err("PlayfulSieve requires two players".into());
    }
    if obs.level == 12 {
        obs.level = 11;
    }
    if op == "simulate" {
        let deck = serde_json::from_value::<Vec<Identity>>(
            value.get("deck").cloned().ok_or("missing sampled deck")?,
        )
        .map_err(|e| e.to_string())?;
        let first = serde_json::from_value::<Option<Action>>(
            value.get("firstAction").cloned().unwrap_or(Value::Null),
        )
        .map_err(|e| e.to_string())?;
        if convention != "HGroup" {
            let budget = endgame_budget.unwrap_or(100);
            let score = simulation::simulate_policy(&obs, &deck, first, |view| {
                let decision = crate::sieve::analyze(convention, view, "decide", budget)?;
                serde_json::from_value(decision["action"].clone()).map_err(|e| e.to_string())
            })?;
            return Ok(json!({"score":score}).to_string());
        }
        let score = match endgame_budget {
            Some(ms) => simulation::simulate_with_budget(&obs, &deck, first, ms)?,
            None => simulation::simulate(&obs, &deck, first)?,
        };
        return Ok(json!({"score":score}).to_string());
    }
    if op == "sample" {
        let seed = value
            .get("seed")
            .and_then(Value::as_u64)
            .ok_or("missing integer seed")?;
        return Ok(json!({"deck":simulation::sample(&obs,seed)?}).to_string());
    }
    if op == "solve-endgame" {
        let monte_carlo = value
            .get("monteCarlo")
            .map(|v| v.as_bool().ok_or("monteCarlo must be boolean"))
            .transpose()?
            .unwrap_or(true);
        let pre_clues: Vec<endgame::PreClue> =
            serde_json::from_value(value.get("preClues").cloned().unwrap_or_else(|| json!([])))
                .map_err(|e| e.to_string())?;
        let budget = endgame_budget.unwrap_or(30_000);
        let result = match convention {
            "HGroup" => endgame::solve_hgroup_json(&obs, budget, monte_carlo, &pre_clues)?,
            "RefSieve" => {
                crate::sieve::solve_endgame(convention, &obs, budget, monte_carlo, &pre_clues)?
            }
            _ => return Err("PlayfulSieve has no upstream endgame solver".into()),
        };
        return Ok(result.to_string());
    }
    if convention != "HGroup" {
        return Ok(crate::sieve::analyze(convention, &obs, &op, endgame_budget.unwrap_or(30_000))?.to_string());
    }
    let game = Game::replay(&obs)?;
    let reply = match op.as_str() {
        "decide" => serde_json::to_value(select_budget(&game, endgame_budget.unwrap_or(30_000))?)
            .map_err(|e| e.to_string())?,
        "candidates" => {
            let mut actions = vec![select_budget(&game, endgame_budget.unwrap_or(30_000))?.action];
            for action in clues::all_actions(&clues::candidates(&game)) {
                if !actions.contains(&action) {
                    actions.push(action);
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
            json!({"actions":actions})
        }
        #[cfg(feature = "upstream-fixtures")]
        "inspect-fixture-hypo" => fixture::stacks(&game.common, &game.players[obs.seat]),
        "inspect-fixes" => json!({"fixes":fix_clues::find(&game,&clues::candidates(&game))}),
        "inspect-urgent" => {
            let clues = clues::candidates(&game);
            let seats=(0..obs.player_count).filter(|&p|p!=obs.seat).map(|p|json!({"seat":p,"loaded":play_order::loaded(&game,p),"early":clues::expects_clue(&game,p),"chop":game.chop(p)})).collect::<Vec<_>>();
            json!({"seats":seats,"actions":urgent::find(&game,&clues,&play_priority::rank(&game),None).into_iter().map(|u|json!({"action":u.action,"reason":u.reason,"tier":u.tier})).collect::<Vec<_>>()})
        }
        "inspect-expected" => {
            let giver = value
                .get("giver")
                .and_then(Value::as_u64)
                .ok_or("missing giver")? as usize;
            if giver >= obs.player_count {
                return Err("invalid giver".into());
            }
            let mut hypo = game.clone();
            hypo.state.current_player = giver;
            hypo.discard_state = None;
            let mut found = Vec::new();
            for target in 0..obs.player_count {
                if target == giver || target == obs.seat {
                    continue;
                }
                for clue in game.state.variant.clues() {
                    if let Some(candidate) = clues::evaluate(&hypo, target, clue) {
                        found.push(candidate);
                    }
                }
            }
            json!({"clues":found})
        }
        "inspect-clues" => json!({"clues":clues::candidates(&game)}),
        "inspect-views" => {
            let seat = value
                .get("player")
                .map(|v| v.as_u64().ok_or("invalid player"))
                .transpose()?
                .unwrap_or(obs.seat as u64);
            let player = game
                .players
                .get(usize::try_from(seat).map_err(|_| "invalid player")?)
                .ok_or("invalid player")?;
            let cards = |view: &elimination::View| {
                view.thoughts.iter().map(|t|json!({"inferred":t.inferred.0,"possible":t.possible.0,"info_lock":t.info_lock.map(|i|i.0),"finesse":t.finesse,"reset":t.reset,"uncertain":t.uncertain,"focused":t.focused})).collect::<Vec<_>>()
            };
            json!({"common":cards(&game.common),"player":cards(player),"hypo":game.common.hypo_plays,"stacks":game.common.hypo_stacks,"linked":game.common.linked_orders})
        }
        "inspect-signals" => signals::inspect(&game),
        "inspect-clue-safety" => {
            let target = value
                .get("target")
                .and_then(Value::as_u64)
                .ok_or("missing clue target")? as usize;
            let clue = serde_json::from_value(value.get("clue").cloned().ok_or("missing clue")?)
                .map_err(|e| e.to_string())?;
            if target >= obs.player_count || target == obs.seat {
                return Err("invalid clue target".into());
            }
            let (safe, discard) = clue_safety::inspect(&game, target, clue)?;
            json!({"safe":safe,"discard":discard})
        }
        "inspect-conventions" => json!({"chopMoved":chop_moves_json(&game)}),
        "inspect" => json!({"beliefs":beliefs_json(&game)}),
        "analyze" => {
            let decision = select_budget(&game, endgame_budget.unwrap_or(30_000))?;
            json!({"action":decision.action,"reason":decision.reason,"beliefs":beliefs_json(&game),"chopMoved":chop_moves_json(&game)})
        }
        _ => return Err(format!("unknown operation {op}")),
    };
    Ok(reply.to_string())
}

use super::{solve_raw, Game, Rate, SearchGame, SearchMove};
use crate::engine::elimination::View;
use crate::model::{Clue, ClueRecord, IdentitySet, Observation, State};
use serde::Deserialize;
use serde_json::{json, Value};

fn json_integer(r: &Rate, numerator: bool) -> Value {
    let n = if numerator { r.numer() } else { r.denom() };
    // Keep integers larger than JavaScript can represent exactly as decimal strings.
    match u64::try_from(n) {
        Ok(v) if v <= (1u64 << 53) - 1 => json!(v),
        _ => Value::String(n.to_string()),
    }
}

pub(crate) fn solve_json(
    game: &impl SearchGame,
    budget_ms: u64,
    monte_carlo: bool,
) -> Result<Value, String> {
    let state = game.state();
    if state.current_player != state.seat || state.ended() || state.hands[state.seat].is_empty() {
        return Err("endgame search requires a live acting observer".to_owned());
    }
    let Some((action, p)) = solve_raw(game, budget_ms, monte_carlo, None) else {
        return Ok(json!({"solved":false,"action":null,"winrate":null}));
    };
    let mut action = match action {
        SearchMove::Physical(a) => json!(a),
        SearchMove::UnspecifiedClue => json!({"type":3,"target":-1,"value":-1}),
    };
    action["playerIndex"] = json!(state.seat);
    Ok(
        json!({"solved":true,"action":action,"winrate":{"numerator":json_integer(&p,true),"denominator":json_integer(&p,false)}}),
    )
}

#[derive(Deserialize)]
pub(crate) struct PreClue {
    pub order: usize,
    clues: Vec<Hint>,
}
#[derive(Deserialize)]
struct Hint {
    #[serde(flatten)]
    clue: Clue,
    giver: usize,
}

/// test-utils.preClue adds positive evidence to just the designated card, then
/// runs elimination. These fixture annotations are independent of turn history.
pub(crate) fn prepare_notes(
    state: &mut State,
    common: &mut View,
    players: &mut [View],
    pre_clues: &[PreClue],
) -> Result<(), String> {
    for pre in pre_clues {
        let players_count = state.player_count();
        let card = state
            .deck
            .get_mut(pre.order)
            .ok_or("preClues order outside initial hands")?;
        if pre.clues.is_empty() || !state.hands[card.owner].contains(&pre.order) {
            return Err("preClues requires a held order and at least one clue".into());
        }
        let mut possible = IdentitySet::all(state.variant);
        for hint in &pre.clues {
            if !hint.clue.valid_in(state.variant)
                || hint.giver >= players_count
                || hint.giver == card.owner
            {
                return Err("invalid preClues hint".into());
            }
            possible = possible.intersect(hint.clue.possibilities(state.variant));
            card.clues.push(ClueRecord {
                clue: hint.clue,
                giver: hint.giver,
                // Real clues start at turn 1; zero orders fixture notes before all of them.
                turn: 0,
            });
        }
        if possible.is_empty() || card.identity.is_some_and(|id| !possible.contains(id)) {
            return Err("preClues contradicts the card".into());
        }
        card.clued = true;
        card.possible = card.possible.intersect(possible);
        for view in std::iter::once(&mut *common).chain(players.iter_mut()) {
            let t = &mut view.thoughts[pre.order];
            t.possible = t.possible.intersect(possible);
            t.inferred = t.possible;
        }
    }
    for view in std::iter::once(common).chain(players.iter_mut()) {
        view.card_elim(state);
        view.good_touch(state);
        view.refresh_links(state);
        view.update_stacks(state, &[]);
    }
    Ok(())
}

pub(crate) fn solve_hgroup_json(
    obs: &Observation,
    budget_ms: u64,
    monte_carlo: bool,
    pre_clues: &[PreClue],
) -> Result<Value, String> {
    if pre_clues.is_empty() {
        return solve_json(&Game::replay(obs)?, budget_ms, monte_carlo);
    }
    let dealt = obs
        .player_count
        .checked_mul(obs.hand_size)
        .ok_or("invalid deal")?;
    let events = obs
        .events
        .get(..dealt)
        .ok_or("preClues requires the initial deal")?
        .to_vec();
    let mut game = Game::replay(&Observation {
        events,
        ..obs.clone()
    })?;
    prepare_notes(
        &mut game.state,
        &mut game.common,
        &mut game.players,
        pre_clues,
    )?;
    game.thoughts
        .clone_from(&game.players[game.state.seat].thoughts);
    for e in &obs.events[dealt..] {
        game.apply(e)?;
    }
    solve_json(&game, budget_ms, monte_carlo)
}

use super::{solve_raw, Game, Rate, SearchGame, SearchMove};
use crate::engine::elimination::View;
pub(crate) use crate::model::PreClue;
use crate::model::{Observation, Opening, State};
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

/// test-utils.preClue adds positive evidence to just the designated card, then
/// runs elimination. These fixture annotations are independent of turn history.
pub(crate) fn prepare_notes(
    state: &mut State,
    common: &mut View,
    players: &mut [View],
    pre_clues: &[PreClue],
) -> Result<(), String> {
    // The puzzle helper assigns public stacks to every model after dealing.
    common.hypo_stacks.clone_from(&state.stacks);
    for view in players.iter_mut() {
        view.hypo_stacks.clone_from(&state.stacks);
    }
    let mut patched = Vec::new();
    for pre in pre_clues {
        let card = state
            .deck
            .get(pre.order)
            .ok_or("preClues order outside initial hands")?;
        common.thoughts[pre.order].possible = card.possible;
        common.thoughts[pre.order].inferred = card.possible;
        patched.push(pre.order);
    }
    if let Some(board) = &state.opening {
        for &order in &board.chop_moved {
            common
                .thoughts
                .get_mut(order)
                .ok_or("chopMoved order outside initial hands")?
                .mark_chop_moved();
            patched.push(order);
        }
    }
    common.card_elim(state);
    common.good_touch(state);
    common.refresh_links(state);
    // test-utils finalizes the common model before team_elim copies its
    // annotated orders to each private view. Private two-player Good Touch
    // otherwise removes trash only from that observer's own hand.
    patched.sort_unstable();
    patched.dedup();
    for view in players {
        for &order in &patched {
            let from = &common.thoughts[order];
            let to = &mut view.thoughts[order];
            let possible = to.possible;
            to.possible = from.possible.intersect(possible);
            to.inferred = from.inferred.intersect(possible);
            to.chop_moved = from.chop_moved;
        }
        view.card_elim(state);
        view.good_touch(state);
        view.refresh_links(state);
        view.update_stacks(state, &[]);
    }
    Ok(())
}

/// The diagnostic solve_game fixtures use the same opening as puzzle replays.
pub(crate) fn with_notes(obs: &Observation, extra: &[PreClue]) -> Observation {
    let mut observation = obs.clone();
    if !extra.is_empty() {
        let board = observation.opening.get_or_insert_with(|| Opening {
            stacks: vec![0; obs.variant.suits()],
            discards: vec![[0; 5]; obs.variant.suits()],
            clue_tokens: 8,
            strikes: 0,
            pre_clues: vec![],
            chop_moved: vec![],
            early_game: None,
        });
        board.pre_clues.extend_from_slice(extra);
    }
    observation
}

pub(crate) fn solve_hgroup_json(
    obs: &Observation,
    budget_ms: u64,
    monte_carlo: bool,
    pre_clues: &[PreClue],
) -> Result<Value, String> {
    solve_json(
        &Game::replay(&with_notes(obs, pre_clues))?,
        budget_ms,
        monte_carlo,
    )
}

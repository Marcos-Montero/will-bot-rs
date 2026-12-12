// Adapted from Will-Bot's H-Group clue finder and find_clue_value.
use super::beliefs::Game;
use crate::model::{Action, Clue, Event};

pub struct Candidate {
    pub action: Action,
    pub value: f64,
    pub play: bool,
    pub save: bool,
    pub finesse: bool,
}

pub fn evaluate(game: &Game, target: usize, clue: Clue) -> Option<Candidate> {
    let state = &game.state;
    let list = state.touched(target, clue);
    let focus = game.focus(target, &list)?;
    let identity = state.deck[focus].identity?;
    let mut hypothetical = game.clone();
    hypothetical
        .apply(&Event::Clue {
            giver: state.seat,
            target,
            clue,
            list: list.clone(),
        })
        .ok()?;
    let connected = hypothetical
        .thoughts
        .iter()
        .zip(&game.thoughts)
        .filter(|(after, before)| after.finesse.is_some() && before.finesse.is_none())
        .count();
    let mut playable = 0;
    let mut new_touched = 0usize;
    let mut precision = 0;
    let mut elimination = 0;
    let mut bad = 0;
    for &o in &state.hands[target] {
        let c = &state.deck[o];
        let id = c.identity?;
        if hypothetical.playable(o) && !game.playable(o) {
            if !state.is_playable(id) {
                return None;
            }
            playable += 1;
        }
        if list.contains(&o) && !c.clued {
            if state.is_basic_trash(id) {
                bad += 1;
            } else {
                new_touched += 1;
                precision += hypothetical.thoughts[o].inferred.len();
            }
        } else if hypothetical.thoughts[o].possible.len() < game.thoughts[o].possible.len() {
            elimination += 1;
        }
    }
    let save = game.chop(target) == Some(focus)
        && (state.is_critical(identity) && (identity.rank != 5 || clue.kind == 1)
            || identity.rank == 2 && clue.kind == 1 && !state.is_basic_trash(identity))
        && !state
            .hands
            .iter()
            .flatten()
            .any(|&o| o != focus && state.deck[o].identity == Some(identity));
    let play = playable > 0 || connected > 0;
    let touched_value = if new_touched > 0 {
        0.51 + 0.1 * (new_touched - 1) as f64
            + (1000.0 / (precision as f64 + 10.0)).round() / 1000.0
    } else {
        0.0
    };
    let value = 0.5 * (playable + connected) as f64 + touched_value + 0.01 * elimination as f64
        - bad as f64;
    Some(Candidate {
        action: Action::clue(target, clue),
        value,
        play,
        save,
        finesse: connected > 0,
    })
}

pub fn candidates(game: &Game) -> Vec<Candidate> {
    if game.state.clue_tokens == 0 {
        return vec![];
    }
    let mut out = Vec::new();
    for target in 0..game.state.hands.len() {
        if target == game.state.seat {
            continue;
        }
        for (kind, values) in [(1, 1..6), (0, 0..5)] {
            for value in values {
                if let Some(c) = evaluate(game, target, Clue { kind, value }) {
                    out.push(c);
                }
            }
        }
    }
    // Stable sort preserves reference clue enumeration for exact ties.
    out.sort_by(|a, b| b.value.total_cmp(&a.value));
    out
}

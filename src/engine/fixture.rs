//! Test-only initializer deltas captured before the pinned JS team's elimination.
use super::elimination::View;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct MentalNote {
    pub(crate) touched: bool,
    clued: bool,
    clues: Vec<ClueRecord>,
}

use crate::model::{ClueRecord, IdentitySet, OpeningHint, State};
use serde::Deserialize;
use serde_json::{json, Value};
use std::cell::RefCell;

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Fixture {
    cards_left: Option<usize>,
    endgame_turns: Option<i16>,
    early_game: Option<bool>,
    deck: Vec<FaceNote>,
    views: Vec<ViewNote>,
    patched: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FaceNote {
    order: usize,
    clued: Option<bool>,
    clues: Option<Vec<OpeningHint>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ViewNote {
    seat: isize,
    cards: Vec<CardNote>,
    hypo_stacks: Option<Vec<u8>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CardNote {
    order: usize,
    possible: Option<u32>,
    inferred: Option<u32>,
    status: Option<String>,
    clued: Option<bool>,
    clues: Option<Vec<OpeningHint>>,
    known: Option<bool>,
    reset: Option<bool>,
    trash: Option<bool>,
}

struct Context {
    fixture: Fixture,
    plain_solver: bool,
    unseated_inspection: bool,
}
thread_local! {
    static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) };
}
struct Clear;
impl Drop for Clear {
    fn drop(&mut self) {
        CONTEXT.with(|cell| *cell.borrow_mut() = None);
    }
}

pub(super) fn run(request: &Value) -> Result<String, String> {
    let command = request["command"]
        .as_str()
        .ok_or("missing fixture command")?;
    if !matches!(
        command,
        "inspect" | "inspect-conventions" | "inspect-fixture-hypo" | "decide" | "solve-endgame"
    ) {
        return Err("unsupported fixture command".into());
    }
    let fixture: Fixture =
        serde_json::from_value(request["fixture"].clone()).map_err(|e| e.to_string())?;
    let mut observation = request["observation"].clone();
    if let Some(early) = fixture.early_game {
        let board = observation
            .get_mut("opening")
            .ok_or("missing public fixture board")?;
        board["earlyGame"] = json!(early);
    }
    let mut input = json!({"op":command, "observation":observation});
    for key in ["endgameBudgetMs", "monteCarlo"] {
        if let Some(value) = request.get(key) {
            input[key] = value.clone();
        }
    }
    let unseated_inspection = command.starts_with("inspect")
        && observation["events"].as_array().is_some_and(|events| {
            observation["playerCount"]
                .as_u64()
                .zip(observation["handSize"].as_u64())
                .and_then(|(n, size)| n.checked_mul(size))
                == Some(events.len() as u64)
        });
    CONTEXT.with(|cell| {
        *cell.borrow_mut() = Some(Context {
            fixture,
            plain_solver: command == "solve-endgame",
            unseated_inspection,
        })
    });
    let _clear = Clear;
    super::decide_json(&input.to_string())
}

// One upstream elimination test explicitly starts four seats into a
// three-player table. It inspects only the initial deal and never acts.
pub(crate) fn allows_unseated_inspection() -> bool {
    CONTEXT.with(|cell| {
        cell.borrow()
            .as_ref()
            .is_some_and(|c| c.unseated_inspection)
    })
}

pub(crate) fn plain_solver() -> bool {
    CONTEXT.with(|cell| cell.borrow().as_ref().is_some_and(|c| c.plain_solver))
}

pub(crate) fn apply_board(state: &mut State) -> Result<(), String> {
    CONTEXT.with(|cell| {
        let context = cell.borrow();
        let Some(context) = context.as_ref() else {
            return Ok(());
        };
        let f = &context.fixture;
        if let Some(n) = f.cards_left {
            state.cards_left = n;
        }
        if let Some(n) = f.endgame_turns {
            state.endgame_turns = usize::try_from(n).ok();
        }
        for note in &f.deck {
            let card = state
                .deck
                .get_mut(note.order)
                .ok_or("fixture order outside deal")?;
            if let Some(clued) = note.clued {
                card.clued = clued;
            }
            if let Some(clues) = &note.clues {
                card.clues = clues
                    .iter()
                    .map(|hint| ClueRecord {
                        clue: hint.clue,
                        giver: hint.giver,
                        turn: 0,
                    })
                    .collect();
            }
        }
        Ok(())
    })
}

pub(crate) fn apply_views(
    state: &State,
    common: &mut View,
    players: &mut [View],
) -> Result<(), String> {
    CONTEXT.with(|cell| {
        let context = cell.borrow();
        let Some(context) = context.as_ref() else {
            return Ok(());
        };
        let f = &context.fixture;
        let allowed = IdentitySet::all(state.variant);
        for patch in &f.views {
            let view = if patch.seat == -1 {
                &mut *common
            } else {
                players
                    .get_mut(usize::try_from(patch.seat).map_err(|_| "invalid fixture seat")?)
                    .ok_or("invalid fixture seat")?
            };
            if let Some(stacks) = &patch.hypo_stacks {
                if stacks.len() != state.variant.suits() || stacks.iter().any(|r| *r > 5) {
                    return Err("invalid hypothesis stacks".into());
                }
                view.hypo_stacks.clone_from(stacks);
            }
            for note in &patch.cards {
                let t = view
                    .thoughts
                    .get_mut(note.order)
                    .ok_or("fixture note outside deal")?;
                for value in [note.possible, note.inferred].into_iter().flatten() {
                    if value & !allowed.0 != 0 {
                        return Err("fixture mask outside variant".into());
                    }
                }
                if let Some(bits) = note.possible {
                    t.possible = IdentitySet(bits);
                }
                if let Some(bits) = note.inferred {
                    t.inferred = IdentitySet(bits);
                }
                if let Some(known) = note.known {
                    t.known = known;
                }
                if let Some(reset) = note.reset {
                    t.reset = reset;
                }
                if let Some(trash) = note.trash {
                    t.trash = trash;
                }
                if let Some(status) = &note.status {
                    match status.as_str() {
                        "chop moved" => t.mark_chop_moved(),
                        "clued" => {}
                        _ => return Err(format!("unsupported fixture status {status}")),
                    }
                }
                if note.clued.is_some() || note.clues.is_some() || note.status.is_some() {
                    let literal = t.fixture_note.get_or_insert_with(MentalNote::default);
                    if let Some(clued) = note.clued {
                        literal.clued = clued;
                    }
                    if let Some(clues) = &note.clues {
                        literal.clues = clues
                            .iter()
                            .map(|hint| ClueRecord {
                                clue: hint.clue,
                                giver: hint.giver,
                                turn: 0,
                            })
                            .collect();
                    }
                    literal.touched = note.status.as_deref() == Some("clued");
                }
            }
        }
        common.card_elim(state);
        common.good_touch(state);
        common.refresh_links(state);
        for player in players {
            for &order in &f.patched {
                let from = common
                    .thoughts
                    .get(order)
                    .ok_or("fixture patch outside deal")?;
                let to = &mut player.thoughts[order];
                let prior = to.possible;
                to.inferred = from.inferred.intersect(prior);
                to.possible = from.possible.intersect(prior);
                to.chop_moved = from.chop_moved;
                if let Some(note) = &from.fixture_note {
                    to.fixture_note = Some(note.clone());
                }
            }
            player.card_elim(state);
            player.good_touch(state);
            player.refresh_links(state);
            player.update_stacks(state, &[]);
        }
        Ok(())
    })
}

pub(crate) fn stacks(common: &View, player: &View) -> Value {
    json!({"common":common.hypo_stacks, "player":player.hypo_stacks})
}

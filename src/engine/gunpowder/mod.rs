//! Finesse's descending suit uses printed ranks throughout the wire protocol.
//! Its seven-suit deck and physical masks are independent of upstream H-Group.
mod policy;
mod state;

use super::simulation::Sampler;
use crate::model::{Action, Event, Identity};
use serde::Deserialize;
use serde_json::{json, Value};
use state::{Board, Layout};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Observation {
    variant: Layout,
    player_count: usize,
    hand_size: usize,
    seat: usize,
    #[serde(default)]
    starting_seat: usize,
    events: Vec<Event>,
}

pub(super) fn uses_extension(input: &Value) -> bool {
    matches!(
        input["variant"].as_str(),
        Some("gunpowder" | "rainbow-gunpowder")
    )
}

pub(super) fn run(input: &Value, op: &str, request: &Value) -> Result<Value, String> {
    if input
        .get("convention")
        .is_some_and(|c| c != "FinesseGunpowder")
    {
        return Err("Gunpowder uses the FinesseGunpowder convention".into());
    }
    if !input["opening"].is_null() {
        return Err("Gunpowder requires a replay from the physical deal".into());
    }
    let obs: Observation = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
    let board = Board::replay(&obs)?;
    match op {
        "sample" => {
            let seed = request["seed"].as_u64().ok_or("missing integer seed")?;
            Ok(json!({"deck":board.sampler()?.deal(seed)}))
        }
        "simulate" => {
            let deck: Vec<Identity> =
                serde_json::from_value(request["deck"].clone()).map_err(|e| e.to_string())?;
            let first = serde_json::from_value(request["firstAction"].clone())
                .map_err(|e| e.to_string())?;
            Ok(json!({"score":simulate(&obs, &board, &deck, first)?}))
        }
        "inspect" => Ok(json!({"beliefs":policy::beliefs(&board)?})),
        "inspect-conventions" => Ok(json!({"chopMoved":[]})),
        "decide" | "candidates" | "analyze" => {
            let choices = policy::choices(&board)?;
            let (action, reason) = choices[0];
            Ok(match op {
                "candidates" => {
                    json!({"actions":choices.into_iter().map(|v| v.0).collect::<Vec<_>>()})
                }
                "analyze" => {
                    json!({"action":action,"reason":reason,"beliefs":policy::beliefs(&board)?,"chopMoved":[]})
                }
                _ => json!({"action":action,"reason":reason}),
            })
        }
        _ => Err(format!("unknown Gunpowder operation {op}")),
    }
}

fn masked_draw(seat: usize, player: usize, order: usize, face: Identity) -> Event {
    let (suit_index, rank) = if seat == player {
        (-1, -1)
    } else {
        (face.suit_index as i8, face.rank as i8)
    };
    Event::Draw {
        player_index: player,
        order,
        suit_index,
        rank,
    }
}

fn simulate(
    obs: &Observation,
    board: &Board,
    deck: &[Identity],
    mut first: Option<Action>,
) -> Result<u8, String> {
    board.validate_deck(deck)?;
    let mut seats = (0..obs.player_count)
        .map(|seat| {
            let mut view = Board::new(obs, seat)?;
            for event in &obs.events {
                if let Event::Draw {
                    player_index,
                    order,
                    ..
                } = *event
                {
                    view.apply(&masked_draw(seat, player_index, order, deck[order]))?;
                } else {
                    view.apply(event)?;
                }
            }
            Ok(view)
        })
        .collect::<Result<Vec<_>, String>>()?;
    loop {
        let actor = seats[0].actor;
        let view = &seats[actor];
        if view.ended() {
            return Ok(view.score());
        }
        let action = match first.take() {
            Some(action) => action,
            None => policy::choices(view)?[0].0,
        };
        let event = view.resolve(action, deck)?;
        let order = view.orders();
        let turn = view.turn;
        let next = (actor + 1) % seats.len();
        for view in &mut seats {
            view.apply(&event)?;
        }
        if seats[0].ended() {
            return Ok(seats[0].score());
        }
        for view in &mut seats {
            if !matches!(event, Event::Clue { .. }) && order < deck.len() {
                view.apply(&masked_draw(view.seat, actor, order, deck[order]))?;
            }
            view.apply(&Event::Turn {
                num: turn,
                current_player_index: next,
            })?;
        }
    }
}

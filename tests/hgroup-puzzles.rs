// SPDX-License-Identifier: GPL-3.0-only
use serde_json::{json, Value};
use will_bot_rs::decide_json;

#[test]
fn a_delayed_reading_of_a_self_prompt_leaves_the_chop_unsafe() {
    // Synthetic two-seat rainbow deal 10006. The 3 clue may ask for a
    // white 2 after its 1, so it cannot protect the yellow 5 on chop.
    let observation: Value =
        serde_json::from_str(include_str!("fixtures/rainbow-self-prompt-save.json")).unwrap();
    let input = json!({"op":"inspect-clue-safety","observation":observation,"target":0,
                       "clue":{"type":1,"value":3}});
    let safety: Value = serde_json::from_str(&decide_json(&input.to_string()).unwrap()).unwrap();
    assert_eq!(safety, json!({"safe":false,"discard":10}));
    let input = json!({"op":"decide","observation":observation,"endgameBudgetMs":0});
    let decision: Value = serde_json::from_str(&decide_json(&input.to_string()).unwrap()).unwrap();
    assert_eq!(
        decision,
        json!({"action":{"type":3,"target":0,"value":5},"reason":"save"})
    );
}

#[test]
fn a_self_prompt_after_a_finesse_requires_level_two() {
    // Finesse synthetic deal 10001, normal, three seats, turn seven.
    // A red 1 played after the 3 clue only demonstrates a red focus if
    // the recipient can connect its red 2 with a self-prompt.
    let mut observation: Value =
        serde_json::from_str(include_str!("fixtures/level-one-self-prompt.json")).unwrap();
    let red_two = 1 << 1;
    let red_three = 1 << 2;
    let white_three = red_three << 20;
    let nonwhite_twos = (0..4).fold(0, |mask, suit| mask | (red_two << (5 * suit)));
    for (level, focus, second, play) in [
        (1, white_three, nonwhite_twos, 0),
        (2, red_three, red_two, 1),
    ] {
        observation["level"] = json!(level);
        let request = json!({"op":"analyze","observation":observation,"endgameBudgetMs":0});
        let result: Value =
            serde_json::from_str(&decide_json(&request.to_string()).unwrap()).unwrap();
        let inference = |order: u64| {
            &result["beliefs"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["order"] == order)
                .unwrap()["inferred"]
        };
        assert_eq!(inference(0), focus, "level {level}, 3 clue");
        assert_eq!(inference(1), second, "level {level}, 2 clue");
        assert_eq!(result["action"], json!({"type":0,"target":play}));
        assert_eq!(result["reason"], "priority-play");
    }
}

#[test]
fn directly_cluing_a_multicolour_connector_cancels_the_symmetric_reading() {
    // Synthetic five-seat deal 10002. Cluing the multicolour 2 cancels a
    // competing interpretation of the former green focus. Once the green 1
    // plays, our blue-clued card is no longer promised as a multicolour 1.
    let mut observation: Value = serde_json::from_str(include_str!(
        "fixtures/symmetric-connector-clued-directly.json"
    ))
    .unwrap();
    let run = |op, view: &Value| -> Value {
        let request = json!({"op":op,"observation":view,"endgameBudgetMs":0});
        serde_json::from_str(&decide_json(&request.to_string()).unwrap()).unwrap()
    };
    let decision = run("analyze", &observation);
    assert_eq!(decision["action"], json!({"type":1,"target":1}));
    assert_eq!(decision["reason"], "chop");
    // The following seat can play its green 2. A second multicolour 2
    // would duplicate the card its clue giver can already identify.
    let green_two = 1u64 << 11;
    let beliefs = run("inspect-views", &observation);
    assert_eq!(beliefs["common"][7]["inferred"], green_two);

    observation["events"].as_array_mut().unwrap().truncate(31);
    let after_clue = run("inspect-views", &observation);
    assert_eq!(after_clue["hypo"].as_u64().unwrap() & (1 << 12), 0);
    observation["events"].as_array_mut().unwrap().truncate(30);
    let before_clue = run("inspect-views", &observation);
    assert_ne!(before_clue["hypo"].as_u64().unwrap() & (1 << 12), 0);
}

#[test]
fn a_distribution_clue_keeps_linked_duplicates_when_scoring_bad_touches() {
    // At the end of a synthetic four-seat game, a 4 clue touches the
    // recipient's yellow 4 and green 4. A green clue touches just one.
    let observation: Value =
        serde_json::from_str(include_str!("fixtures/distribution-linked-fours.json")).unwrap();
    let run = |op| -> Value {
        let input = json!({"op":op,"observation":observation,"endgameBudgetMs":0});
        serde_json::from_str(&decide_json(&input.to_string()).unwrap()).unwrap()
    };
    let clues = run("inspect-clues");
    let green = json!({"type":2,"target":3,"value":2});
    let rank = json!({"type":3,"target":3,"value":4});
    for (action, touches) in [(&green, 1), (&rank, 2)] {
        let clue = clues["clues"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| &c["action"] == action)
            .unwrap();
        assert_eq!(clue["bad"], touches);
    }
    assert_eq!(
        run("decide"),
        json!({"action":green,"reason":"efficient-clue"})
    );
}

#[test]
fn original_puzzles_preserve_every_observed_inference_and_chop_move() {
    // Beliefs and chopMoved were captured inside Will 1.12.0's original tests.
    // The rank-three clue decision was also queried on the same actor observation.
    for row in include_str!("fixtures/hgroup-puzzles.ndjson").lines() {
        let case: Value = serde_json::from_str(row).unwrap();
        let run = |op: &str| -> Value {
            let input = json!({"op": op, "endgameBudgetMs": 0, "observation": case["observation"]});
            serde_json::from_str(&decide_json(&input.to_string()).unwrap()).unwrap()
        };
        let expected = &case["expected"];
        assert_eq!(
            run("inspect")["beliefs"],
            expected["beliefs"],
            "{}",
            case["id"]
        );
        assert_eq!(
            run("inspect-conventions")["chopMoved"],
            expected["chopMoved"],
            "{}",
            case["id"]
        );
        if let Some(policy) = case.get("policy") {
            assert_eq!(run("decide"), *policy, "{}", case["id"]);
        }
    }
}

#[test]
fn a_rank_clue_rules_out_a_waiting_connection_before_testing_discard_safety() {
    // Rainbow, five seats, seed 10004, turn 19. A four clue misses card 26,
    // excluding the white-four reading. Seat four can now play card 26,
    // leaving a safe discard of 21 for seat zero with no clue tokens.
    let observation: Value =
        serde_json::from_str(include_str!("fixtures/rainbow-four-save.json")).unwrap();
    let safety = json!({"op":"inspect-clue-safety", "observation":observation,
                        "target":4, "clue":{"type":1,"value":4}});
    let decision = json!({"op":"decide", "observation":observation, "endgameBudgetMs":0});
    for (request, expected) in [
        (safety, json!({"safe":true,"discard":21})),
        (
            decision,
            json!({"action":{"type":3,"value":4,"target":4},"reason":"save"}),
        ),
    ] {
        let actual: Value =
            serde_json::from_str(&decide_json(&request.to_string()).unwrap()).unwrap();
        assert_eq!(actual, expected);
    }
}

#[test]
fn a_symmetric_route_through_an_ambiguous_playable_does_not_create_a_new_play() {
    // At turn seven seat 1's colour clue touches a blue one. The receiver
    // can also read a blue two connected through our two clued ones. By
    // turn ten, cluing seat 3 would not add a playable to the common view.
    let observation: Value =
        serde_json::from_str(include_str!("fixtures/rainbow-observer-playable.json")).unwrap();
    let input = json!({"op":"decide","observation":observation,"endgameBudgetMs":0});
    let result: Value = serde_json::from_str(&decide_json(&input.to_string()).unwrap()).unwrap();
    assert_eq!(
        result,
        json!({"action":{"type":0,"target":17},"reason":"inferred-play"})
    );
}

#[test]
fn playing_another_card_can_decline_a_genuine_finesse() {
    // At turn 30 our red 3 declines the finesse on slot 33. Keeping the
    // white-2 interpretation would change which play connects on the final turn.
    let observation: Value =
        serde_json::from_str(include_str!("fixtures/skipped-own-finesse-rainbow.json")).unwrap();
    let mut prefix = observation.clone();
    let events = prefix["events"].as_array_mut().unwrap();
    let turn = events
        .iter()
        .position(|event| event["type"] == "turn" && event["num"] == 30)
        .unwrap();
    events.truncate(turn + 1);
    let inspect = json!({"op":"inspect","observation":prefix});
    let view: Value = serde_json::from_str(&decide_json(&inspect.to_string()).unwrap()).unwrap();
    let card = view["beliefs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["order"] == 33)
        .unwrap();
    assert_eq!(card["inferred"], card["possible"]);
    let decide = json!({"op":"decide","observation":observation,"endgameBudgetMs":0});
    let result: Value = serde_json::from_str(&decide_json(&decide.to_string()).unwrap()).unwrap();
    assert_eq!(
        result,
        json!({"action":{"type":0,"target":47},"reason":"last-turn-play"})
    );
}

#[test]
fn shared_playable_routes_preserve_the_other_rainbow_connection() {
    // Will 1.12.0 level-11.js:587. A red two and a rainbow two can both
    // connect through our same queued card. Recording another wait for it
    // would remove the rainbow three from a subsequent red clue.
    let observation: Value =
        serde_json::from_str(include_str!("fixtures/rainbow-shared-playable.json")).unwrap();
    let req = json!({"op":"inspect","observation":observation});
    let reply: Value = serde_json::from_str(&decide_json(&req.to_string()).unwrap()).unwrap();
    let card = reply["beliefs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["order"] == 11)
        .unwrap();
    assert_eq!(card["inferred"], 4_194_307);
}

#[test]
fn rainbow_clue_values_include_visible_prompts_and_privately_known_giver_cards() {
    // At turn four a prompt for the rainbow two makes the three a play clue.
    // In the second game, the giver could identify their green two privately;
    // a later three clue cannot claim an extra newly playable card.
    for (fixture, target, rank) in [
        (include_str!("fixtures/rainbow-colour-prompt.json"), 2, 3),
        (include_str!("fixtures/rainbow-known-giver.json"), 0, 1),
    ] {
        let observation: Value = serde_json::from_str(fixture).unwrap();
        let req = json!({"op":"decide","observation":observation,"endgameBudgetMs":0});
        let reply: Value = serde_json::from_str(&decide_json(&req.to_string()).unwrap()).unwrap();
        assert_eq!(
            reply,
            json!({"action":{"type":3,"target":target,"value":rank},"reason":"efficient-clue"})
        );
    }
}

#[test]
fn a_colour_reclue_cannot_promise_a_rank_a_known_copy_already_supplies() {
    // At turn 53 seat 2 can see the other white 3 (order 32) after the
    // known white 2 (33). Re-cluing white 3 (35) would reset that focus.
    let mut observation: Value =
        serde_json::from_str(include_str!("fixtures/colour-reclue-known-connector.json")).unwrap();
    let decide = json!({"op":"decide","observation":observation,"endgameBudgetMs":0});
    let result: Value = serde_json::from_str(&decide_json(&decide.to_string()).unwrap()).unwrap();
    assert_eq!(
        result,
        json!({"action":{"type":2,"target":3,"value":4},"reason":"endgame-stall"})
    );
    observation["events"].as_array_mut().unwrap().push(json!({
        "type":"clue", "giver":2, "target":1, "clue":{"type":0,"value":4}, "list":[35]
    }));
    let inspect = json!({"op":"inspect-views","observation":observation});
    let result: Value = serde_json::from_str(&decide_json(&inspect.to_string()).unwrap()).unwrap();
    assert_eq!(result["common"][35]["reset"], true);
}

#[test]
fn a_layered_playable_can_connect_a_colour_without_a_waiting_connection() {
    // Both yellow 1 and yellow 2 were direct readings of the preceding clue.
    // The rank-one clue now gives seats 0 and 4 a play, protecting both chops.
    let observation: Value =
        serde_json::from_str(include_str!("fixtures/layered-playable-colour.json")).unwrap();
    let request = json!({"op":"decide","observation":observation,"endgameBudgetMs":0});
    let choice: Value = serde_json::from_str(&decide_json(&request.to_string()).unwrap()).unwrap();
    assert_eq!(
        choice,
        json!({"action":{"type":3,"target":0,"value":1},"reason":"alternative-save"})
    );
}

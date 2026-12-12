// SPDX-License-Identifier: GPL-3.0-only
use serde_json::{json, Value};
use will_bot_rs::decide_json;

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

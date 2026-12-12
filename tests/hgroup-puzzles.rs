// SPDX-License-Identifier: GPL-3.0-only
use serde_json::{json, Value};
use will_bot_rs::decide_json;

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

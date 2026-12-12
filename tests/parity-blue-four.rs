// SPDX-License-Identifier: GPL-3.0-only
use serde_json::{json, Value};
use will_bot_rs::decide_json;

#[test]
fn demonstrated_finesse_preserves_reference_misplay_across_suits() {
    // All five ordinary suits behave identically under these clue and reveal events.
    for suit in 0..5 {
        let mut obs: Value =
            serde_json::from_str(include_str!("../oracle/fixtures/blue-four.json")).unwrap();
        let flip = |v: &mut Value| match v.as_i64() {
            Some(3) => *v = json!(suit),
            Some(s) if s == suit => *v = json!(3),
            _ => {}
        };
        for event in obs["events"].as_array_mut().unwrap() {
            if let Some(value) = event.get_mut("suitIndex") {
                flip(value);
            }
            if event["type"] == "clue" && event["clue"]["type"] == 0 {
                flip(&mut event["clue"]["value"]);
            }
        }
        let decision: Value =
            serde_json::from_str(&decide_json(&obs.to_string()).unwrap()).unwrap();
        assert_eq!(
            decision,
            json!({"action":{"type":0,"target":34},"reason":"priority-play"})
        );
        let inspect = |view: &Value| {
            let input = json!({"op":"inspect","observation":view});
            let output: Value =
                serde_json::from_str(&decide_json(&input.to_string()).unwrap()).unwrap();
            output["beliefs"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["order"] == 34)
                .unwrap()
                .clone()
        };
        assert_eq!(
            inspect(&obs),
            json!({"order":34,"possible":15 << (suit*5),"inferred":4 << (suit*5)})
        );
        obs["events"].as_array_mut().unwrap().pop();
        let before_turn = inspect(&obs);
        assert_eq!(
            before_turn["possible"].as_u64().unwrap() & (4 << (suit * 5)),
            0
        );
    }
}

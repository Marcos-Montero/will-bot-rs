//! Exercise the boundary between the public endpoint and the optional test adapter.
use serde_json::{json, Value};
use will_bot_rs::decide_json;

fn request() -> Value {
    let events: Vec<_> = (0..10)
        .map(|order| {
            let own = order < 5;
            json!({"type":"draw","order":order,"playerIndex":usize::from(!own),
            "suitIndex":if own {-1} else {order-5}, "rank":if own {-1} else {1}})
        })
        .collect();
    json!({"op":"upstream-fixture","command":"inspect",
        "observation":{"variant":"base","playerCount":2,"handSize":5,"level":1,"seat":0,"events":events},
        "fixture":{"deck":[],"views":[{"seat":-1,"cards":[{"order":0,"inferred":2}]}],"patched":[0]}})
}

#[test]
#[cfg(not(feature = "upstream-fixtures"))]
fn production_endpoint_rejects_private_initializer_deltas() {
    assert_eq!(
        decide_json(&request().to_string()).unwrap_err(),
        "unknown operation upstream-fixture"
    );
}

#[test]
#[cfg(feature = "upstream-fixtures")]
fn diagnostic_notes_are_confined_to_one_request_even_after_errors() {
    let mut r = request();
    let run =
        |r: &Value| serde_json::from_str::<Value>(&decide_json(&r.to_string()).unwrap()).unwrap();
    let normal = json!({"op":"inspect","observation":r["observation"]});
    let original = run(&normal);
    assert_ne!(original["beliefs"][0]["inferred"], json!(2));
    assert_eq!(run(&r)["beliefs"][0]["inferred"], json!(2));
    assert_eq!(run(&normal), original);
    r["fixture"]["views"][0]["cards"][0]["order"] = json!(99);
    assert!(decide_json(&r.to_string()).is_err());
    assert_eq!(run(&normal), original);
}

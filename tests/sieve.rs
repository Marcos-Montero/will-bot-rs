//! Golden turns from JS 1.12.0, commit 7fe9664. Card lists are newest first.
use serde_json::{json, Value};
use will_bot_rs::decide_json;

fn observation(
    convention: &str,
    partner: &[(i8, i8)],
    seat: usize,
    clue: Option<(u8, u8)>,
) -> Value {
    let alice = [(1, 2), (4, 1), (1, 4), (0, 5), (4, 2)];
    let hands = [&alice[..], partner];
    let mut events = vec![];
    for (p, hand) in hands.iter().enumerate() {
        for &(s, r) in hand.iter().rev() {
            let (suit, rank) = if p == seat { (-1, -1) } else { (s, r) };
            events.push(json!({"type":"draw","playerIndex":p,"order":events.len(),"suitIndex":suit,"rank":rank}));
        }
    }
    if let Some((kind, value)) = clue {
        let list = partner
            .iter()
            .rev()
            .enumerate()
            .filter(|(_, &(s, r))| {
                if kind == 0 {
                    s == value as i8
                } else {
                    r == value as i8
                }
            })
            .map(|(i, _)| 5 + i)
            .collect::<Vec<_>>();
        events.push(json!({"type":"clue","giver":0,"target":1,"clue":{"type":kind,"value":value},"list":list}));
        events.push(json!({"type":"turn","num":1,"currentPlayerIndex":1}));
    }
    json!({"variant":"base","level":1,"playerCount":2,"handSize":5,"seat":seat,"convention":convention,"events":events})
}
fn run(op: &str, obs: &Value) -> Value {
    let request = json!({"op":op,"observation":obs,"endgameBudgetMs":0});
    serde_json::from_str(&decide_json(&request.to_string()).unwrap()).unwrap()
}

#[test]
fn opposite_colour_references_and_private_beliefs() {
    let cases = [
        (
            "RefSieve",
            [(3, 1), (2, 2), (0, 2), (0, 3), (2, 5)],
            9,
            33522687,
            33554431,
        ),
        (
            "PlayfulSieve",
            [(2, 2), (3, 1), (0, 2), (0, 3), (2, 5)],
            8,
            33522671,
            33554415,
        ),
    ];
    for (conv, hand, focus, possible, other) in cases {
        let opening = observation(conv, &hand, 0, None);
        assert_eq!(
            run("decide", &opening)["action"],
            json!({"type":2,"value":2,"target":1}),
            "{conv}"
        );
        let after = observation(conv, &hand, 1, Some((0, 2)));
        let result = run("analyze", &after);
        assert_eq!(result["calledToPlay"], json!([focus]), "{conv}");
        assert_eq!(
            result["beliefs"][focus],
            json!({"order":focus,"possible":possible,"inferred":1081377}),
            "{conv}"
        );
        assert_eq!(result["beliefs"][2]["possible"], json!(other), "{conv}");
        assert_eq!(
            result["action"],
            json!({"type":if conv=="RefSieve"{2}else{3},"target":0,"value":1}),
            "{conv}"
        );
        assert_eq!(run("candidates", &after)["actions"][0], result["action"]);
    }
}

#[test]
fn discard_reference_skips_the_touched_cards_and_rank_at_the_edge_can_lock() {
    let hand = [(2, 5), (3, 3), (0, 1), (0, 3), (0, 5)];
    for conv in ["PlayfulSieve", "RefSieve"] {
        let obs = observation(conv, &hand, 1, Some((1, 3)));
        assert_eq!(
            run("inspect-conventions", &obs)["calledToDiscard"],
            json!([7])
        );
    }
    let hand = [(2, 4), (3, 2), (0, 1), (0, 5), (4, 5)];
    let obs = observation("RefSieve", &hand, 1, Some((1, 5)));
    assert_eq!(
        run("inspect-conventions", &obs)["chopMoved"],
        json!([7, 8, 9])
    );
}

#[test]
fn empty_rank_clue_can_dump_a_playful_hand_without_a_referential_target() {
    let hand = [(0, 1), (0, 2), (1, 4), (2, 5), (3, 5)];
    let obs = observation("PlayfulSieve", &hand, 0, Some((1, 3)));
    assert_eq!(run("inspect-conventions", &obs)["calledToDiscard"], json!([5,6,7,8,9]));
    let obs = observation("RefSieve", &hand, 0, Some((1, 3)));
    let request = json!({"op":"inspect","observation":obs});
    let err = decide_json(&request.to_string()).unwrap_err();
    assert!(err.contains("reclue has no touched target"), "{err}");
}

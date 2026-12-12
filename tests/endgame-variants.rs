//! Recorded decisions from the original Will-Bot 7fe9664 solver and its deadline fallback.
use serde_json::{json, Value};
use will_bot_rs::{
    decide_json,
    model::{Action, Clue, Event, Identity, IdentitySet, Observation, Variant},
};

fn decide(observation: &Value, budget_ms: u64) -> (Action, String) {
    let request = json!({"op":"decide", "observation":observation, "endgameBudgetMs":budget_ms});
    let reply: Value = serde_json::from_str(&decide_json(&request.to_string()).unwrap()).unwrap();
    (
        serde_json::from_value(reply["action"].clone()).unwrap(),
        reply["reason"].as_str().unwrap().to_owned(),
    )
}

#[test]
fn fully_known_final_play_survives_an_expired_search_in_both_conventions() {
    let mut observation: Value =
        serde_json::from_str(include_str!("../oracle/fixtures/last-winning-play.json")).unwrap();
    for convention in ["HGroup", "RefSieve"] {
        observation["convention"] = json!(convention);
        for budget in [0, 30_000] {
            assert_eq!(
                decide(&observation, budget),
                (Action::play(49), "endgame-search".into())
            );
        }
    }
}

#[test]
fn referential_fallback_gives_the_rank_clue_when_too_many_identities_are_unseen() {
    let mut observation: Value = serde_json::from_str(include_str!(
        "../oracle/fixtures/positional-search-branch.json"
    ))
    .unwrap();
    observation["convention"] = json!("RefSieve");
    let action = Action::clue(1, Clue { kind: 1, value: 1 });
    assert_eq!(
        decide(&observation, 30_000),
        (action, "referential-play-clue".into())
    );
    assert_eq!(
        decide(&observation, 0),
        (action, "referential-play-clue".into())
    );
}

// The public referee's seededDeck uses a 32-bit LCG and a Fisher–Yates shuffle.
fn deck(variant: Variant, mut seed: u32) -> Vec<Identity> {
    let mut cards = Vec::new();
    for id in IdentitySet::all(variant).iter() {
        cards.extend(std::iter::repeat_n(id, usize::from(variant.copies(id))));
    }
    for i in (1..cards.len()).rev() {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let j = ((u64::from(seed) * (i as u64 + 1)) >> 32) as usize;
        cards.swap(i, j);
    }
    cards
}

// p/d name the physical order, c/r the colour or rank given to the other seat.
fn seeded_history(variant: Variant, history: &str) -> Value {
    let physical = deck(variant, 51_201);
    let moves: Vec<_> = history.split_whitespace().collect();
    let seat = moves.len() % 2;
    let draw = |order: usize, player_index: usize| {
        let id = physical[order];
        Event::Draw {
            player_index,
            order,
            suit_index: if player_index == seat {
                -1
            } else {
                id.suit_index as i8
            },
            rank: if player_index == seat {
                -1
            } else {
                id.rank as i8
            },
        }
    };
    let mut hands: [Vec<usize>; 2] = [(0..5).collect(), (5..10).collect()];
    let mut events: Vec<_> = (0..10).map(|o| draw(o, o / 5)).collect();
    let mut next = 10;
    let mut stacks = vec![0; variant.suits()];
    for (i, action) in moves.iter().enumerate() {
        let (giver, target) = (i % 2, (i + 1) % 2);
        let (kind, argument) = action.split_at(1);
        let value: usize = argument.parse().unwrap();
        match kind {
            "p" | "d" => {
                let order = value;
                let id = physical[order];
                let stack = &mut stacks[usize::from(id.suit_index)];
                let success = kind == "p" && *stack + 1 == id.rank;
                let play_or_discard = if success {
                    *stack = id.rank;
                    Event::Play {
                        player_index: giver,
                        order,
                        suit_index: id.suit_index,
                        rank: id.rank,
                    }
                } else {
                    Event::Discard {
                        player_index: giver,
                        order,
                        suit_index: id.suit_index,
                        rank: id.rank,
                        failed: kind == "p",
                    }
                };
                events.push(play_or_discard);
                hands[giver].remove(hands[giver].iter().position(|&held| held == order).unwrap());
                if next < physical.len() {
                    events.push(draw(next, giver));
                    hands[giver].push(next);
                    next += 1;
                }
            }
            "c" | "r" => {
                let clue = Clue {
                    kind: u8::from(kind == "r"),
                    value: value as u8,
                };
                let list = hands[target]
                    .iter()
                    .copied()
                    .filter(|&o| clue.matches_in(variant, physical[o]))
                    .collect();
                events.push(Event::Clue {
                    giver,
                    target,
                    clue,
                    list,
                });
            }
            _ => panic!("unknown fixture action {action}"),
        }
        events.push(Event::Turn {
            num: i + 1,
            current_player_index: target,
        });
    }
    let raw = json!({"variant":variant,"level":1,"playerCount":2,"handSize":5,"seat":seat,"events":events});
    let observation: Observation = serde_json::from_value(raw.clone()).unwrap();
    assert!(will_bot_rs::model::State::replay(&observation)
        .unwrap()
        .in_endgame());
    raw
}

#[test]
fn solver_and_fallback_play_discard_and_clue_in_special_suits() {
    // At this seed the original JS takes the same physical move by a different
    // policy when its 30-second search clock expires before the first check.
    let examples = [
        (Variant::Black5, "r1 c3 p1 r2 c3 p8 r5 d7 d2 d5 d3 c2 p15 r5 d10 r2 d16 r1 p17 c3 p19 c4 p18 r3 r4 p12 r2 p22 p0 p11 p21 p9 d24 r1 p26 d14 p13 c2 p20 d23 c4 p30 p31 d25 d28 r5 p32 d27 c0 p39 r5 p36 r5 p41",
            Action::discard(29), "endgame-search", "chop"),
        (Variant::White5, "r1 r1 p0 c1 r2 p5 p10 r2 p12 r3 c1 p9 p1 p11 c3 p16 d13 r5 d18 d7 c0 c0 p3 p20 d21 r2 p19 d14 r4 p8 d23 r3 p4 d17 r1 p26 d24 c0 p31 p6 p2 d22 r3 p29 d27 d25 r4 p36 d28 r4 p32 d30 d34 d33 c0 p44 d37 r5 p41 c2 p47",
            Action::clue(0, Clue {kind:1,value:5}), "endgame-clue", "efficient-clue"),
        (Variant::Brown5,"r2 c4 c4 r3 p3 c1 p10 c3 d4 r3 p12 r5 c1 d9 c2 d14 r2 d15 r1 d16 r1 d17 r2 d18 r4 d19 r1 d6 c0 d21 c1 d20 c4 d7 r2 d24 c2 d25 c2 d26 r2 d27 c4 d28 r2 d29 c2 d30 r2 d31 c4 d23 r2 d33 r1 d5 c2 d34 r4 d36 r2 d32 r1 d37 d2 c4 d40 p22 p11 p38 d41 p35 c1",
            Action::play(8), "endgame-search", "inferred-play"),
    ];
    for (variant, history, action, solved, fallback) in examples {
        let observation = seeded_history(variant, history);
        assert_eq!(
            decide(&observation, 30_000),
            (action, solved.into()),
            "{variant:?}"
        );
        assert_eq!(
            decide(&observation, 0),
            (action, fallback.into()),
            "{variant:?}"
        );
    }
}

#[test]
fn referential_search_cannot_deal_another_players_forgotten_face_to_the_observer() {
    // At turn 53, four useful identities disappear from private notes after
    // discards. Upstream solve_game declines the position before enumerating.
    let mut observation = seeded_history(Variant::Base, "r1 p5 c1 p10 r4 p9 c4 p12 d4 d13 d14 c3 p16 d15 d17 r2 p3 c4 p20 r3 p2 r3 p21 d7 p1 c2 p19 r1 p26 p8 r1 p28 d0 d24 c2 p31 d30 d32 d33 d34 r3 p6 r2 p18 d35 d37 d39 c2 p25 d11 r1 d40 p41");
    observation["convention"] = json!("RefSieve");
    for budget in [0, 30_000] {
        assert_eq!(decide(&observation, budget).0, Action::play(29));
    }
}

#[test]
fn shared_solver_matches_the_original_fraction_and_action() {
    let fixtures: Vec<Value> =
        serde_json::from_str(include_str!("../oracle/fixtures/exact-endgames.json")).unwrap();
    for fixture in fixtures {
        let response = decide_json(&fixture["request"].to_string()).unwrap();
        let reply: Value = serde_json::from_str(&response).unwrap();
        assert_eq!(reply, fixture["expected"], "{}", fixture["id"]);
    }
}

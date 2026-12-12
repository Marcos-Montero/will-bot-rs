// SPDX-License-Identifier: GPL-3.0-only
use serde_json::{json, Value};
use will_bot_rs::{decide_json, model::Identity};

fn face(suit_index: u8, rank: u8) -> Identity {
    Identity { suit_index, rank }
}

fn full_deck(suits: u8) -> Vec<Identity> {
    (0..suits)
        .flat_map(|suit| {
            (1..=5).flat_map(move |rank| {
                let depth = if suit == suits - 1 { 6 - rank } else { rank };
                std::iter::repeat_n(face(suit, rank), usize::from(face(suit, depth).copies()))
            })
        })
        .collect()
}

fn draw(owner: usize, observer: usize, order: usize, id: Identity) -> Value {
    let (suit, rank) = if owner == observer {
        (-1, -1)
    } else {
        (i32::from(id.suit_index), i32::from(id.rank))
    };
    json!({"type":"draw","playerIndex":owner,"order":order,"suitIndex":suit,"rank":rank})
}

fn deal(suits: u8, observer: usize, deck: &[Identity]) -> Value {
    let variant = if suits == 6 {
        "gunpowder"
    } else {
        "rainbow-gunpowder"
    };
    let events: Vec<_> = (0..10).map(|o| draw(o / 5, observer, o, deck[o])).collect();
    json!({"variant":variant,"convention":"FinesseGunpowder","playerCount":2,"handSize":5,"seat":observer,"events":events})
}

fn call(request: Value) -> Result<Value, String> {
    serde_json::from_str(&decide_json(&request.to_string())?).map_err(|e| e.to_string())
}

#[test]
fn printed_rank_clues_and_colour_exclusions_survive_the_seventh_suit() {
    let deck = [
        face(6, 5),
        face(5, 3),
        face(0, 5),
        face(0, 2),
        face(6, 1),
        face(0, 3),
        face(1, 2),
        face(2, 2),
        face(3, 3),
        face(4, 4),
    ];
    let mut obs = deal(7, 0, &deck);
    obs["startingSeat"] = json!(1);
    let events = obs["events"].as_array_mut().unwrap();
    events.push(
        json!({"type":"clue","giver":1,"target":0,"clue":{"type":0,"value":0},"list":[1,2,3]}),
    );
    events.push(json!({"type":"turn","num":1,"currentPlayerIndex":0}));
    events
        .push(json!({"type":"clue","giver":0,"target":1,"clue":{"type":1,"value":3},"list":[5,8]}));
    events.push(json!({"type":"turn","num":2,"currentPlayerIndex":1}));
    events
        .push(json!({"type":"clue","giver":1,"target":0,"clue":{"type":1,"value":5},"list":[0,2]}));
    events.push(json!({"type":"turn","num":3,"currentPlayerIndex":0}));
    let beliefs = call(json!({"op":"inspect","observation":obs})).unwrap()["beliefs"].clone();
    let bit = |s, r| 1u64 << (5 * s + r - 1);
    let printed_fives: u64 = (0..7).map(|s| bit(s, 5)).sum();
    let red_and_rainbow: u64 = (1..=5).map(|r| bit(0, r) | bit(5, r)).sum();
    assert_eq!(beliefs[0]["possible"], printed_fives & !red_and_rainbow);
    assert_eq!(beliefs[2]["possible"], printed_fives & red_and_rainbow);
    assert!(beliefs[0]["inferred"].as_u64().unwrap() & (1u64 << 34) != 0);

    let mut hidden = obs.clone();
    hidden["events"][0]["rank"] = json!(5);
    hidden["events"][0]["suitIndex"] = json!(6);
    assert!(call(json!({"op":"inspect","observation":hidden}))
        .unwrap_err()
        .contains("hidden"));
    let mut bad = obs.clone();
    bad["events"][12]["list"] = json!([5]);
    assert!(call(json!({"op":"sample","observation":bad,"seed":3})).is_err());

    for seed in 0..12 {
        let result = call(json!({"op":"sample","observation":obs,"seed":seed})).unwrap();
        let drawing: Vec<Identity> = serde_json::from_value(result["deck"].clone()).unwrap();
        let sorted = |cards: Vec<Identity>| {
            let mut faces = cards
                .into_iter()
                .map(|id| (id.suit_index, id.rank))
                .collect::<Vec<_>>();
            faces.sort_unstable();
            faces
        };
        assert_eq!(drawing.len(), 70);
        assert_eq!(&drawing[5..10], &deck[5..10]);
        assert_eq!(drawing[0].rank, 5);
        assert!(![0, 5].contains(&drawing[0].suit_index));
        assert_eq!(sorted(drawing), sorted(full_deck(7)));
    }
}

#[test]
fn reversed_runs_score_thirty_and_thirty_five() {
    for suits in [6u8, 7] {
        let score = usize::from(suits) * 5;
        let sequence: Vec<_> = (1..=5)
            .flat_map(|depth| {
                (0..suits)
                    .map(move |suit| face(suit, if suit == suits - 1 { 6 - depth } else { depth }))
            })
            .collect();
        let mut deck = Vec::new();
        for player in 0..2 {
            deck.extend(sequence.iter().skip(player).step_by(2).take(5).copied());
        }
        deck.extend_from_slice(&sequence[10..]);
        let mut extra = full_deck(suits);
        for id in &sequence {
            let pos = extra.iter().position(|v| v == id).unwrap();
            extra.remove(pos);
        }
        deck.extend_from_slice(&extra);
        let last_actor = (score - 1) % 2;
        let mut obs = deal(suits, last_actor, &deck);
        let mut powder_first = None;
        for t in 0..score - 1 {
            let actor = t % 2;
            let order = if t < 10 { (actor * 5) + (t / 2) } else { t };
            let id = deck[order];
            if id.suit_index == suits - 1 && id.rank == 5 {
                powder_first = Some(obs["events"].as_array().unwrap().len());
            }
            let es = obs["events"].as_array_mut().unwrap();
            es.push(json!({"type":"play","playerIndex":actor,"order":order,"suitIndex":id.suit_index,"rank":id.rank}));
            es.push(draw(actor, last_actor, 10 + t, deck[10 + t]));
            es.push(json!({"type":"turn","num":t+1,"currentPlayerIndex":1-actor}));
        }
        assert_eq!(sequence[score - 1], face(suits - 1, 1));
        assert_eq!(call(json!({"op":"simulate","observation":obs,"deck":deck,"firstAction":{"type":0,"target":score-1}})).unwrap()["score"],score);
        let mut wrong = obs.clone();
        let p = powder_first.unwrap();
        wrong["events"][p]["type"] = json!("discard");
        wrong["events"][p]["failed"] = json!(true);
        assert!(call(json!({"op":"inspect","observation":wrong})).is_err());
    }
}

#[test]
fn forecast_replays_orders_above_sixty_three_and_returns_a_physical_score() {
    let suits = 7;
    let deck = full_deck(suits);
    let mut obs = deal(suits, 0, &deck);
    let mut hands = [vec![0, 1, 2, 3, 4], vec![5, 6, 7, 8, 9]];
    let mut next = 10;
    let mut turn = 0;
    while next < 70 {
        let giver = turn % 2;
        let target = 1 - giver;
        let rank = deck[hands[target][0]].rank;
        let list: Vec<_> = hands[target]
            .iter()
            .copied()
            .filter(|&o| deck[o].rank == rank)
            .collect();
        let es = obs["events"].as_array_mut().unwrap();
        es.push(json!({"type":"clue","giver":giver,"target":target,"clue":{"type":1,"value":rank},"list":list}));
        turn += 1;
        es.push(json!({"type":"turn","num":turn,"currentPlayerIndex":target}));
        let order = hands[target].remove(0);
        let id = deck[order];
        es.push(json!({"type":"discard","playerIndex":target,"order":order,"rank":id.rank,"suitIndex":id.suit_index}));
        es.push(draw(target, 0, next, deck[next]));
        hands[target].push(next);
        next += 1;
        turn += 1;
        es.push(json!({"type":"turn","num":turn,"currentPlayerIndex":giver}));
    }
    let inspection = call(json!({"op":"inspect","observation":obs})).unwrap();
    assert_eq!(
        inspection["beliefs"].as_array().unwrap().last().unwrap()["order"],
        69
    );
    let choices = call(json!({"op":"candidates","observation":obs})).unwrap();
    let decision = call(json!({"op":"analyze","observation":obs})).unwrap();
    assert_eq!(decision["action"], choices["actions"][0]);
    assert_eq!(decision["beliefs"], inspection["beliefs"]);
    let score = call(json!({"op":"simulate","observation":obs,"deck":deck})).unwrap()["score"]
        .as_u64()
        .unwrap();
    assert!(score <= 2, "only two final actions remain");
    let mut extra = deck;
    extra[69] = extra[0];
    assert!(call(json!({"op":"simulate","observation":obs,"deck":extra})).is_err());
}

#[test]
fn the_printed_one_refunds_the_token_and_the_printed_five_only_starts_the_run() {
    let deck = [
        face(5, 5),
        face(5, 4),
        face(5, 3),
        face(5, 2),
        face(5, 1),
        face(0, 1),
        face(0, 2),
        face(0, 3),
        face(0, 4),
        face(0, 5),
        face(1, 1),
        face(1, 1),
        face(1, 2),
        face(1, 2),
        face(1, 3),
        face(1, 3),
        face(1, 4),
        face(1, 4),
        face(1, 5),
    ];
    let mut obs = deal(6, 1, &deck);
    obs["startingSeat"] = json!(1);
    let events = obs["events"].as_array_mut().unwrap();
    events.push(json!({"type":"clue","giver":1,"target":0,"clue":{"type":1,"value":5},"list":[0]}));
    events.push(json!({"type":"turn","num":1,"currentPlayerIndex":0}));
    for t in 0..9 {
        let player = t % 2;
        let order = player * 5 + t / 2;
        let id = deck[order];
        let events = obs["events"].as_array_mut().unwrap();
        events.push(json!({"type":"play","playerIndex":player,"order":order,"suitIndex":id.suit_index,"rank":id.rank}));
        events.push(draw(player, 1, 10 + t, deck[10 + t]));
        events.push(json!({"type":"turn","num":t+2,"currentPlayerIndex":1-player}));
        if player == 0 {
            let choices = call(json!({"op":"candidates","observation":obs})).unwrap();
            let may_discard = choices["actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a["type"] == 1);
            assert_eq!(may_discard, id.rank != 1, "powder rank {}", id.rank);
        }
    }
}

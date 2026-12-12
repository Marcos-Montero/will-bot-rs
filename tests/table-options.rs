// SPDX-License-Identifier: GPL-3.0-only
use serde_json::{json, Value};
use will_bot_rs::model::{Action, Clue, Event, Identity, Observation, State, Variant};

#[test]
fn init_data_hand_options_match_state_and_leave_table_metadata_out_of_the_observation() {
    for (players, standard) in [(2, 5), (3, 5), (4, 4), (5, 4), (6, 3)] {
        for (less, extra, delta) in [
            (false, false, 0),
            (true, false, -1),
            (false, true, 1),
            (true, true, -1),
        ] {
            let input = json!({
                "playerNames": vec!["anonymous"; players], "ourPlayerIndex":players-1, "events":[],
                "options":{"numPlayers":999, "startingPlayer":1, "oneLessCard":less, "oneExtraCard":extra,
                    "variantName":"Rainbow (6 Suits)", "emptyClues":true, "deckPlays":true,
                    "allOrNothing":true, "detrimentalCharacters":true, "speedrun":true}
            });
            let obs: Observation = serde_json::from_value(input).unwrap();
            assert_eq!(obs.hand_size, (standard + delta) as usize);
            assert_eq!(obs.player_count, players);
            assert_eq!(obs.seat, players - 1);
            assert_eq!(obs.level, 1);
            assert_eq!(obs.variant.suits(), 6);
            assert_eq!(State::new(&obs).unwrap().current_player, 0);
            let public = serde_json::to_value(&obs).unwrap();
            assert!(public.get("options").is_none() && public.get("playerNames").is_none());
        }
    }

    let explicit: Observation = serde_json::from_value(json!({
        "playerCount":2, "playerNames":["a","b","c"], "seat":1, "startingSeat":1,
        "variant":"base", "handSize":5, "options":{"variantName":"unselected", "oneLessCard":true},
        "events":[]
    }))
    .unwrap();
    assert_eq!(
        (explicit.player_count, explicit.hand_size, explicit.variant),
        (2, 5, Variant::Base)
    );
    assert_eq!(State::new(&explicit).unwrap().current_player, 1);
}

#[test]
fn custom_names_preserve_upstream_regexes_across_reconstruction() {
    let names = [
        "Pale Muddy",
        "Jet Black",
        "Ultra Dark Prism",
        "Dark Faint Pink",
        "Deep Cocoa",
        "Dark Brown Pearl",
    ];
    let variant: Variant = serde_json::from_value(json!({"suits": names})).unwrap();
    let restored = serde_json::from_value(serde_json::to_value(variant).unwrap()).unwrap();
    assert_eq!(variant, restored);
    for v in [variant, restored] {
        for (suit, name) in names.iter().enumerate() {
            for term in [
                "Muddy",
                "Brown",
                "Cocoa",
                "Black",
                "Dark Brown",
                "Dark Prism",
                "Dark Pink",
            ] {
                assert_eq!(
                    v.suit_has(suit as u8, term),
                    name.contains(term),
                    "{name} - {term}"
                );
            }
            assert!(!v.suit_is(suit as u8, "Black"));
        }
        assert_eq!(
            v.copies(Identity {
                suit_index: 1,
                rank: 1
            }),
            1
        );
        assert!(Clue { kind: 1, value: 5 }.matches_in(
            v,
            Identity {
                suit_index: 3,
                rank: 2
            }
        ));
        assert!(!Clue { kind: 1, value: 2 }.matches_in(
            v,
            Identity {
                suit_index: 0,
                rank: 2
            }
        ));
    }
}

#[test]
fn empty_server_clue_spends_a_token_and_supplies_only_negative_information() {
    let identities: Vec<_> = (0..10)
        .map(|order| Identity {
            suit_index: (order % 5) as u8,
            rank: if order < 5 { 3 } else { 2 },
        })
        .collect();
    let obs: Observation = serde_json::from_value(json!({
        "playerCount":2, "seat":0, "options":{"variantName":"No Variant","emptyClues":true},
        "events":identities.iter().enumerate().map(|(order,id)| json!({"type":"draw","order":order,
            "playerIndex":order/5, "suitIndex":if order<5 {-1} else {i32::from(id.suit_index)},
            "rank":if order<5 {-1} else {i32::from(id.rank)}
        })).collect::<Vec<_>>()
    }))
    .unwrap();
    let empty = Clue { kind: 1, value: 3 };
    for seat in 0..2 {
        let mut game = State::replay(&obs.for_seat(seat, &identities).unwrap()).unwrap();
        assert!(!game.legal_actions().contains(&Action::clue(1, empty)));
        game.apply(&Event::Clue {
            giver: 0,
            target: 1,
            clue: empty,
            list: vec![],
        })
        .unwrap();
        assert_eq!(game.clue_tokens, 7);
        for &order in &game.hands[1] {
            let card = &game.deck[order];
            assert!(!card.clued);
            assert!(card.possible.iter().all(|id| id.rank != 3));
        }
    }
    let mut game = State::replay(&obs).unwrap();
    assert!(game
        .apply(&Event::Clue {
            giver: 0,
            target: 1,
            clue: Clue { kind: 1, value: 2 },
            list: vec![]
        })
        .is_err());
    assert_eq!(game.clue_tokens, 8);
}

#[test]
fn endgame_puzzle_installs_the_opening_after_interpreting_the_last_draw() {
    // conventionless/endgame.js:213. Donald's rank-clued yellow 4 remains
    // possible in each of his other slots immediately after setup.
    let mut cards = vec![(-1, -1); 4];
    cards.extend([
        (2, 5),
        (3, 1),
        (1, 2),
        (3, 4),
        (0, 2),
        (0, 4),
        (1, 5),
        (0, 3),
        (1, 4),
        (1, 1),
        (2, 1),
        (2, 2),
    ]);
    let events: Vec<_> = cards.into_iter().enumerate().map(|(order,(suit,rank))|
        json!({"type":"draw", "order":order, "playerIndex":order/4, "suitIndex":suit, "rank":rank})
    ).collect();
    let observation = json!({
        "variant":"base", "seat":0, "playerCount":4, "startingSeat":2, "events":events,
        "opening":{"stacks":[3,3,3,5,5], "strikes":0, "clueTokens":0,
        "discards":[[2,0,0,0,0],[1,0,0,1,0],[1,0,1,1,0],[0,1,1,0,0],[2,1,1,1,0]],
        "preClues":[
            {"order":1,"clues":[{"type":1,"value":4,"giver":3},{"type":0,"value":0,"giver":1}]},
            {"order":0,"clues":[{"type":1,"value":4,"giver":3},{"type":0,"value":2,"giver":1}]},
            {"order":4,"clues":[{"type":1,"value":5,"giver":0}]},
            {"order":10,"clues":[{"type":0,"value":1,"giver":0}]},
            {"order":12,"clues":[{"type":1,"value":4,"giver":0}]}
        ]}
    });
    let request = json!({"op":"inspect", "observation":observation}).to_string();
    let output: Value = serde_json::from_str(&will_bot_rs::decide_json(&request).unwrap()).unwrap();
    let cards = output["beliefs"].as_array().unwrap();
    for order in 13..=15 {
        assert_eq!(
            cards[order],
            json!({"order":order,"possible":36272,"inferred":36272})
        );
    }
}

#[test]
fn rejected_final_draw_can_be_retried_on_the_same_public_opening() {
    let events: Vec<_> = (0..9)
        .map(|o| {
            json!({"type":"draw","order":o,"playerIndex":o/5,
        "suitIndex":if o<5 {-1} else {o-5},"rank":if o<5 {-1} else {2}})
        })
        .collect();
    let obs: Observation = serde_json::from_value(json!({"variant":"base","playerCount":2,"seat":0,
        "events":events,"opening":{"stacks":[0,0,0,0,5],"discards":vec![[0u8;5];5],"clueTokens":8,"strikes":0}})).unwrap();
    let mut game = State::replay(&obs).unwrap();
    let before = game.clone();
    let draw = |rank| Event::Draw {
        player_index: 1,
        order: 9,
        suit_index: 4,
        rank,
    };
    assert!(game.apply(&draw(5)).is_err());
    assert_eq!(game, before);
    game.apply(&draw(2)).unwrap();
    assert_eq!(game.deck.len(), 10);
}

#[test]
fn abbreviation_collisions_preserve_distinct_physical_copies_and_colour_clues() {
    // All six collisions in upstream getShortForms with the pinned suit catalog.
    for (name, first, second) in [
        ("Ambiguous & Brown (5 Suits)", 3, 4),
        ("Very Ambiguous & Brown (4 Suits)", 1, 3),
        ("Extremely Ambiguous & Pink (6 Suits)", 0, 5),
        ("Extremely Ambiguous & Pink (5 Suits)", 0, 4),
        ("Extremely Ambiguous & Brown (6 Suits)", 4, 5),
        ("Dual-Color & Pink (6 Suits)", 3, 5),
    ] {
        let o: Observation =
            serde_json::from_value(json!({"variant":name,"seat":0,"playerCount":2,"events":[]}))
                .unwrap();
        let v = o.variant;
        let l = Identity {
            suit_index: first,
            rank: 5,
        };
        let r = Identity {
            suit_index: second,
            rank: 5,
        };
        assert_eq!(v.log_index(l), v.log_index(r), "{name}");
        assert_eq!(v.copies(l) + v.copies(r), 2, "{name}");
        assert!(Clue {
            kind: 0,
            value: first
        }
        .matches_in(v, l));
        assert!(!Clue {
            kind: 0,
            value: first
        }
        .matches_in(v, r));
        assert!(Clue {
            kind: 0,
            value: second
        }
        .matches_in(v, r));
    }

    let names = ["Pale Mist", "Bright Cloud", "Opaque Fog", "Pale Mist"];
    let variant: Variant =
        serde_json::from_value(json!({"suits":names,"shortForms":["x","x","y","z"]})).unwrap();
    let id = |suit_index| Identity {
        suit_index,
        rank: 2,
    };
    assert_eq!(variant.log_index(id(0)), variant.log_index(id(1)));
    assert_ne!(variant.log_index(id(0)), variant.log_index(id(3)));
    let restored: Variant = serde_json::from_value(serde_json::to_value(variant).unwrap()).unwrap();
    assert_eq!(restored, variant);
    assert!(Clue { kind: 0, value: 0 }.matches_in(variant, id(3)));
}

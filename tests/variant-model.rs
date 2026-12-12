//! Literal clue and physical deck fixtures from Will-Bot 7fe9664 and its Hanabi Live catalog.
//! Each row lists rank masks 1–5 followed by the legal colour masks in upstream order.
//! A zero rank mask denotes a forbidden clue. Bit (5 * suit + rank - 1) names one identity.
use will_bot_rs::model::{Action, Clue, Event, Identity, IdentitySet, Observation, State, Variant};

type Profile = (&'static str, &'static str, usize, &'static [u32]);

#[rustfmt::skip]
const PROFILES: &[Profile] = &[
    ("base", "No Variant", 50, &[0x108421, 0x210842, 0x421084, 0x842108, 0x1084210, 0x1f, 0x3e0, 0x7c00, 0xf8000, 0x1f00000]),
    ("base6", "6 Suits", 60, &[0x2108421, 0x4210842, 0x8421084, 0x10842108, 0x21084210, 0x1f, 0x3e0, 0x7c00, 0xf8000, 0x1f00000, 0x3e000000]),
    ("black5", "Black (5 Suits)", 45, &[0x108421, 0x210842, 0x421084, 0x842108, 0x1084210, 0x1f, 0x3e0, 0x7c00, 0xf8000, 0x1f00000]),
    ("black6", "Black (6 Suits)", 55, &[0x2108421, 0x4210842, 0x8421084, 0x10842108, 0x21084210, 0x1f, 0x3e0, 0x7c00, 0xf8000, 0x1f00000, 0x3e000000]),
    ("white5", "White (5 Suits)", 50, &[0x108421, 0x210842, 0x421084, 0x842108, 0x1084210, 0x1f, 0x3e0, 0x7c00, 0xf8000]),
    ("white6", "White (6 Suits)", 60, &[0x2108421, 0x4210842, 0x8421084, 0x10842108, 0x21084210, 0x1f, 0x3e0, 0x7c00, 0xf8000, 0x1f00000]),
    ("rainbow5", "Rainbow (5 Suits)", 50, &[0x108421, 0x210842, 0x421084, 0x842108, 0x1084210, 0x1f0001f, 0x1f003e0, 0x1f07c00, 0x1ff8000]),
    ("rainbow", "Rainbow (6 Suits)", 60, &[0x2108421, 0x4210842, 0x8421084, 0x10842108, 0x21084210, 0x3e00001f, 0x3e0003e0, 0x3e007c00, 0x3e0f8000, 0x3ff00000]),
    ("prism5", "Prism (5 Suits)", 50, &[0x108421, 0x210842, 0x421084, 0x842108, 0x1084210, 0x110001f, 0x2003e0, 0x407c00, 0x8f8000]),
    ("prism6", "Prism (6 Suits)", 60, &[0x2108421, 0x4210842, 0x8421084, 0x10842108, 0x21084210, 0x200001f, 0x40003e0, 0x8007c00, 0x100f8000, 0x21f00000]),
    ("pink5", "Pink (5 Suits)", 50, &[0x1f08421, 0x1f10842, 0x1f21084, 0x1f42108, 0x1f84210, 0x1f, 0x3e0, 0x7c00, 0xf8000, 0x1f00000]),
    ("pink6", "Pink (6 Suits)", 60, &[0x3e108421, 0x3e210842, 0x3e421084, 0x3e842108, 0x3f084210, 0x1f, 0x3e0, 0x7c00, 0xf8000, 0x1f00000, 0x3e000000]),
    ("brown5", "Brown (5 Suits)", 50, &[0x8421, 0x10842, 0x21084, 0x42108, 0x84210, 0x1f, 0x3e0, 0x7c00, 0xf8000, 0x1f00000]),
    ("brown6", "Brown (6 Suits)", 60, &[0x108421, 0x210842, 0x421084, 0x842108, 0x1084210, 0x1f, 0x3e0, 0x7c00, 0xf8000, 0x1f00000, 0x3e000000]),
    ("omni5", "Omni (5 Suits)", 50, &[0x1f08421, 0x1f10842, 0x1f21084, 0x1f42108, 0x1f84210, 0x1f0001f, 0x1f003e0, 0x1f07c00, 0x1ff8000]),
    ("omni6", "Omni (6 Suits)", 60, &[0x3e108421, 0x3e210842, 0x3e421084, 0x3e842108, 0x3f084210, 0x3e00001f, 0x3e0003e0, 0x3e007c00, 0x3e0f8000, 0x3ff00000]),
    ("muddyRainbow5", "Muddy Rainbow (5 Suits)", 50, &[0x8421, 0x10842, 0x21084, 0x42108, 0x84210, 0x1f0001f, 0x1f003e0, 0x1f07c00, 0x1ff8000]),
    ("muddyRainbow6", "Muddy Rainbow (6 Suits)", 60, &[0x108421, 0x210842, 0x421084, 0x842108, 0x1084210, 0x3e00001f, 0x3e0003e0, 0x3e007c00, 0x3e0f8000, 0x3ff00000]),
    ("cocoaRainbow5", "Cocoa Rainbow (5 Suits)", 45, &[0x8421, 0x10842, 0x21084, 0x42108, 0x84210, 0x1f0001f, 0x1f003e0, 0x1f07c00, 0x1ff8000]),
    ("cocoaRainbow6", "Cocoa Rainbow (6 Suits)", 55, &[0x108421, 0x210842, 0x421084, 0x842108, 0x1084210, 0x3e00001f, 0x3e0003e0, 0x3e007c00, 0x3e0f8000, 0x3ff00000]),
    ("darkRainbow5", "Dark Rainbow (5 Suits)", 45, &[0x108421, 0x210842, 0x421084, 0x842108, 0x1084210, 0x1f0001f, 0x1f003e0, 0x1f07c00, 0x1ff8000]),
    ("darkRainbow6", "Dark Rainbow (6 Suits)", 55, &[0x2108421, 0x4210842, 0x8421084, 0x10842108, 0x21084210, 0x3e00001f, 0x3e0003e0, 0x3e007c00, 0x3e0f8000, 0x3ff00000]),
    ("pinkOnes5", "Pink-Ones (5 Suits)", 50, &[0x0, 0x318c63, 0x5294a5, 0x94a529, 0x118c631, 0x1f, 0x3e0, 0x7c00, 0xf8000, 0x1f00000]),
    ("pinkOnes6", "Pink-Ones (6 Suits)", 60, &[0x0, 0x6318c63, 0xa5294a5, 0x1294a529, 0x2318c631, 0x1f, 0x3e0, 0x7c00, 0xf8000, 0x1f00000, 0x3e000000]),
    ("deceptiveOnes5", "Deceptive-Ones (5 Suits)", 50, &[0x0, 0x310843, 0x4210a4, 0x842508, 0x108c210, 0x1f, 0x3e0, 0x7c00, 0xf8000, 0x1f00000]),
    ("deceptiveOnes6", "Deceptive-Ones (6 Suits)", 60, &[0x0, 0x4310843, 0xa4210a4, 0x10842508, 0x2108c210, 0x1f, 0x3e0, 0x7c00, 0xf8000, 0x1f00000, 0x3e000000]),
];

fn parse_variant(name: &str) -> Variant {
    serde_json::from_value(serde_json::json!(name)).unwrap()
}

fn fixture_clues(masks: &[u32]) -> impl Iterator<Item = (Clue, IdentitySet)> + '_ {
    masks.iter().enumerate().map(|(i, mask)| {
        let clue = if i < 5 {
            Clue {
                kind: 1,
                value: (i + 1) as u8,
            }
        } else {
            Clue {
                kind: 0,
                value: (i - 5) as u8,
            }
        };
        (clue, IdentitySet(*mask))
    })
}

/// The recipient holds every rank of the specified suit. Both seats can replay
/// the same physical deal without ever receiving the faces of their own cards.
fn opening(variant: Variant, suit: u8, seat: usize) -> Observation {
    let events = (0..10)
        .map(|order| {
            let player_index = order / 5;
            let (suit_index, rank) = if player_index == seat {
                (-1, -1)
            } else {
                let visible = if player_index == 1 {
                    suit
                } else {
                    (suit + 1) % variant.suits() as u8
                };
                (visible as i8, (order % 5 + 1) as i8)
            };
            Event::Draw {
                player_index,
                order,
                suit_index,
                rank,
            }
        })
        .collect();
    Observation {
        opening: None,
        starting_seat: 0,
        variant,
        player_count: 2,
        hand_size: 5,
        level: 1,
        seat,
        events,
    }
}

#[test]
fn catalog_matches_upstream_identities_colour_and_rank_clues_and_physical_counts() {
    for &(key, official, deck_size, masks) in PROFILES {
        let variant = parse_variant(key);
        assert_eq!(parse_variant(official), variant);
        assert_eq!(serde_json::to_value(variant).unwrap(), key);
        assert_eq!(variant.deck_size(), deck_size, "{official}");
        assert_eq!(
            usize::from(variant.colour_count()),
            masks.len() - 5,
            "{official}"
        );
        let all = IdentitySet::all(variant);
        assert_eq!(all.len(), 5 * variant.suits());
        for id in all.iter() {
            let dark = deck_size % 10 == 5 && usize::from(id.suit_index) == variant.suits() - 1;
            let expected = if dark {
                1
            } else {
                [3, 2, 2, 2, 1][usize::from(id.rank - 1)]
            };
            assert_eq!(variant.copies(id), expected, "{official} {id:?}");
        }
        let legal: Vec<_> = fixture_clues(masks)
            .filter_map(|(clue, mask)| (!mask.is_empty()).then_some(clue))
            .collect();
        assert_eq!(variant.clues().collect::<Vec<_>>(), legal);
        for (clue, mask) in fixture_clues(masks) {
            assert_eq!(clue.valid_in(variant), !mask.is_empty());
            assert_eq!(clue.possibilities(variant), mask, "{official} {clue:?}");
            for id in all.iter() {
                assert_eq!(
                    clue.matches_in(variant, id),
                    mask.contains(id),
                    "{official} {clue:?} {id:?}"
                );
            }
        }
        let invalid = Clue {
            kind: 0,
            value: variant.colour_count(),
        };
        assert!(!invalid.valid_in(variant));
        assert!(invalid.possibilities(variant).is_empty());
    }
    assert_eq!(parse_variant("rainbow6"), Variant::Rainbow);
    assert!(serde_json::from_value::<Variant>(serde_json::json!("gunpowder")).is_err());
}

#[test]
fn legal_actions_and_both_seats_literal_evidence_agree_with_the_upstream_clue_masks() {
    for &(key, _, deck_size, masks) in PROFILES {
        let variant = parse_variant(key);
        for suit in 0..variant.suits() as u8 {
            let actor = State::replay(&opening(variant, suit, 0)).unwrap();
            let recipient = State::replay(&opening(variant, suit, 1)).unwrap();
            assert_eq!(actor.cards_left, deck_size - 10);
            assert_eq!(actor.max_score(), 5 * variant.suits() as u8);
            let mut legal: Vec<_> = actor.hands[0].iter().copied().map(Action::play).collect();
            for (clue, expected) in fixture_clues(masks) {
                let hits: Vec<_> = actor.hands[1]
                    .iter()
                    .copied()
                    .filter(|order| {
                        expected.contains(Identity {
                            suit_index: suit,
                            rank: (order - 4) as u8,
                        })
                    })
                    .collect();
                assert_eq!(actor.touched(1, clue), hits, "{key} {suit} {clue:?}");
                if hits.is_empty() {
                    continue;
                }
                legal.push(Action::clue(1, clue));
                let event = Event::Clue {
                    giver: 0,
                    target: 1,
                    clue,
                    list: hits.clone(),
                };
                for mut state in [actor.clone(), recipient.clone()] {
                    state.apply(&event).unwrap();
                    for &order in &state.hands[1] {
                        let touched = hits.contains(&order);
                        let possible = if touched {
                            expected
                        } else {
                            IdentitySet::all(variant).subtract(expected)
                        };
                        let card = &state.deck[order];
                        assert_eq!(card.possible, possible);
                        assert_eq!(card.clued, touched);
                        assert_eq!(card.identity.is_some(), state.seat == 0);
                    }
                }
            }
            assert_eq!(actor.legal_actions(), legal, "{key} {suit}");
        }
    }
}

#[test]
fn losing_a_unique_dark_card_closes_its_stack_and_rejects_repeated_copies() {
    for variant in [
        Variant::Black5,
        Variant::DarkRainbow6,
        Variant::CocoaRainbow5,
        Variant::Rainbow,
    ] {
        let suit = variant.suits() as u8 - 1;
        // Player 0 holds the last suit and the observing player 1 holds the previous suit.
        let observation = opening(variant, suit - 1, 1);
        let mut state = State::replay(&observation).unwrap();
        let card = Identity {
            suit_index: suit,
            rank: 3,
        };
        let unique = variant != Variant::Rainbow;
        assert_eq!(state.is_critical(card), unique);
        state
            .apply(&Event::Discard {
                player_index: 0,
                order: 2,
                suit_index: suit,
                rank: 3,
                failed: true,
            })
            .unwrap();
        assert_eq!(
            state.max_ranks[usize::from(suit)],
            if unique { 2 } else { 5 }
        );
        assert_eq!(state.is_critical(card), !unique);
        let before = state.clone();
        let replacement = Event::Draw {
            player_index: 0,
            order: 10,
            suit_index: suit as i8,
            rank: 3,
        };
        assert_eq!(state.apply(&replacement).is_err(), unique);
        if unique {
            assert_eq!(state, before);
        }
    }
}

#[test]
fn hand_size_matches_upstream_with_both_table_options() {
    for (players, standard) in [(2, 5), (3, 5), (4, 4), (5, 4), (6, 3)] {
        let mut observation = Observation {
            opening: None,
            starting_seat: 0,
            variant: Variant::Base6,
            player_count: players,
            hand_size: standard,
            level: 12,
            seat: players - 1,
            events: vec![],
        };
        for size in 0usize..=7 {
            observation.hand_size = size;
            assert_eq!(
                State::new(&observation).is_ok(),
                size.abs_diff(standard) <= 1,
                "{players}p {size}"
            );
        }
    }
}

#[test]
fn raw_variant_translates_colour_indices_and_distinguishes_direct_rank_clues() {
    let descriptor = serde_json::json!({
        "name": "mixed", "suits": ["White", "Red", "Dark Prism", "Brown", "Omni"],
        "criticalRank": 2, "specialRank": 3, "specialRankNoClueColors": true,
        "specialRankAllClueRanks": true, "clueRanks": [2, 5],
    });
    let variant: Variant = serde_json::from_value(descriptor.clone()).unwrap();
    assert_eq!(variant.colour_count(), 2);
    assert_eq!(variant.colour_suit_index(0), Some(1));
    assert_eq!(variant.colour_suit_index(1), Some(3));
    let rank = |value| Clue { kind: 1, value };
    let colour = |value| Clue { kind: 0, value };
    let id = |suit_index, rank| Identity { suit_index, rank };
    assert!(!colour(0).matches_in(variant, id(2, 3)));
    assert!(colour(1).matches_in(variant, id(2, 2)));
    assert!(colour(0).matches_in(variant, id(4, 3))); // Rainbow precedes special rank.
    assert!(!rank(5).matches_in(variant, id(3, 3))); // Brown precedes special rank.
    assert!(rank(5).matches_in(variant, id(1, 3)));
    assert!(variant.clues().any(|c| c == rank(1)));
    assert!(!variant.clues().any(|c| c == rank(3)));
    assert_eq!(
        variant.direct_clues(id(1, 3)).collect::<Vec<_>>(),
        [rank(2), rank(5)]
    );
    assert_eq!(variant.copies(id(0, 2)), 1);
    assert_eq!(variant.copies(id(2, 1)), 1);
    let output = serde_json::to_value(variant).unwrap();
    assert_eq!(output["suits"], descriptor["suits"]);
    assert_eq!(serde_json::from_value::<Variant>(output).unwrap(), variant);
}

#[test]
fn raw_descriptors_support_three_suits_through_six_and_guard_the_mask_limit() {
    for size in 0..=7 {
        let d = serde_json::json!({ "suits": (0..size).map(|i| format!("test{i}")).collect::<Vec<_>>() });
        let result = serde_json::from_value::<Variant>(d);
        assert_eq!(result.is_ok(), (3..=6).contains(&size));
        if let Ok(variant) = result {
            assert_eq!(variant.deck_size(), 10 * size);
            assert_eq!(IdentitySet::all(variant).len(), 5 * size);
            assert_eq!(
                serde_json::from_value::<Variant>(serde_json::to_value(variant).unwrap()).unwrap(),
                variant
            );
        }
    }
}

/// Set WILL_VARIANT_CATALOG to packages/game/src/json/variants.json from Hanabi
/// Live d3151f30e4a844aa3fb7d04f852de729bc337ad0, then run:
/// cargo test --test variant-model complete_upstream_catalog -- --ignored
#[test]
#[ignore = "requires the Hanabi Live variants.json and Node"]
fn complete_upstream_catalog() {
    use serde_json::Value;
    let catalog = std::env::var("WILL_VARIANT_CATALOG").expect("set WILL_VARIANT_CATALOG");
    let script = r#"
        import {readFileSync} from "node:fs";
        import {all_identities,cardCount,cardTouched,colourableSuits,direct_clues} from "./oracle/reference/src/variants.js";
        import {State} from "./oracle/reference/src/basics/State.js";
        import {resolveVariant} from "./oracle/reference/finesse-variants.js";
        const index = c => c.type === 0 ? 5 + c.value : c.value - 1;
        const pack = clues => clues.reduce((bits,c)=>bits | (1 << index(c)), 0);
        const variants = JSON.parse(readFileSync(process.argv[1],"utf8"));
        for (const v of variants) {
            const ids = all_identities(v.suits);
            const colors = colourableSuits(v);
            const clues = [1,2,3,4,5].map(value=>({type:1,value}))
                .concat(colors.map((_,value)=>({type:0,value})));
            const masks = clues.map(c => ids.reduce((bits,id,i)=>bits | (+cardTouched(id,v,c) << i),0));
            const touched = (_,c) => ids.filter(id=>cardTouched(id,v,c));
            const legal = State.prototype.allValidClues.call({variant:v,hands:[ids],clueTouched:touched},0);
            const letters = resolveVariant(v).shortForms;
            const logKeys = ids.map(({suitIndex,rank})=>5*letters.indexOf(letters[suitIndex])+rank-1);
            console.log(JSON.stringify({v, masks, logKeys, legal:pack(legal), copies:ids.map(id=>cardCount(v,id)),
                direct:ids.map(id=>pack(direct_clues(v,0,id)))}));
        }
    "#;
    let reference = std::process::Command::new("node")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["--input-type=module", "-e", script, &catalog])
        .output()
        .unwrap();
    assert!(
        reference.status.success(),
        "{}",
        String::from_utf8_lossy(&reference.stderr)
    );
    let bit = |c: Clue| {
        1u32 << if c.kind == 0 {
            5 + c.value
        } else {
            c.value - 1
        }
    };
    let mut count = 0;
    for line in String::from_utf8(reference.stdout).unwrap().lines() {
        let row: Value = serde_json::from_str(line).unwrap();
        let name = &row["v"]["name"];
        let variant: Variant = serde_json::from_value(row["v"].clone()).unwrap();
        for key in [name, &row["v"]["id"]] {
            let from_key: Observation = serde_json::from_value(serde_json::json!({
                "variant":key, "level":1, "playerCount":2, "handSize":5, "seat":0, "events":[]
            })).unwrap();
            assert_eq!(from_key.variant.deck_size(), variant.deck_size(), "{name}");
            assert_eq!(from_key.variant.clues().map(|clue| clue.possibilities(from_key.variant))
                .collect::<Vec<_>>(), variant.clues().map(|clue| clue.possibilities(variant)).collect::<Vec<_>>(), "{name}");
        }
        let round_trip = serde_json::to_value(variant).unwrap();
        assert_eq!(round_trip["suits"], row["v"]["suits"], "{name}");
        assert_eq!(
            serde_json::from_value::<Variant>(round_trip).unwrap(),
            variant
        );
        let masks: Vec<_> = (1..=5)
            .map(|value| Clue { kind: 1, value })
            .chain((0..variant.colour_count()).map(|value| Clue { kind: 0, value }))
            .map(|clue| clue.possibilities(variant).0)
            .collect();
        assert_eq!(serde_json::json!(masks), row["masks"], "{name}");
        let legal = variant
            .clues()
            .filter(|c| !c.possibilities(variant).is_empty())
            .fold(0, |bits, c| bits | bit(c));
        assert_eq!(serde_json::json!(legal), row["legal"], "{name}");
        let mut size = 0;
        for (i, id) in IdentitySet::all(variant).iter().enumerate() {
            let copies = variant.copies(id);
            assert_eq!(serde_json::json!(variant.log_index(id)), row["logKeys"][i], "{name} {id:?}");
            size += usize::from(copies);
            assert_eq!(serde_json::json!(copies), row["copies"][i], "{name} {id:?}");
            let direct = variant.direct_clues(id).fold(0, |bits, c| bits | bit(c));
            assert_eq!(serde_json::json!(direct), row["direct"][i], "{name} {id:?}");
        }
        assert_eq!(variant.deck_size(), size);
        count += 1;
    }
    assert!(count > 0);
    println!("compared {count} complete upstream variant profiles");
}

#[test]
fn starting_seat_survives_private_projection_without_rotating_the_deal() {
    let mut observation = opening(Variant::Base, 4, 0);
    assert!(serde_json::to_value(&observation)
        .unwrap()
        .get("startingSeat")
        .is_none());
    observation.starting_seat = 1;
    let physical = (0..10)
        .map(|o| Identity {
            suit_index: if o < 5 { 0 } else { 4 },
            rank: (o % 5 + 1) as u8,
        })
        .collect::<Vec<_>>();
    let mut actor = State::replay(&observation.for_seat(1, &physical).unwrap()).unwrap();
    let mut other = State::replay(&observation).unwrap();
    assert_eq!(actor.current_player, 1);
    assert!(other.legal_actions().is_empty());
    assert_eq!(actor.hands, [vec![4, 3, 2, 1, 0], vec![9, 8, 7, 6, 5]]);
    let clue = Clue { kind: 1, value: 5 };
    assert!(actor.legal_actions().contains(&Action::clue(0, clue)));
    for state in [&mut actor, &mut other] {
        state
            .apply(&Event::Clue {
                giver: 1,
                target: 0,
                clue,
                list: vec![4],
            })
            .unwrap();
        state
            .apply(&Event::Turn {
                num: 1,
                current_player_index: 0,
            })
            .unwrap();
        assert_eq!(state.current_player, 0);
    }
    observation.starting_seat = 2;
    assert!(State::replay(&observation).is_err());
}

#[test]
fn public_opening_excludes_spent_cards_from_samples_and_private_views() {
    use serde_json::{json, Value};
    let board = json!({"stacks":[2,0,0,0,0], "discards":[[2,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]],
        "clueTokens":3, "strikes":1});
    let events: Vec<_> = (0..10).map(|o| json!({"type":"draw","playerIndex":o/5,"order":o,
        "suitIndex":if o<5 {-1} else {1+(o-5)%4}, "rank":if o<5 {-1} else {2}})).collect();
    let observation = json!({"variant":"base","playerCount":2,"handSize":5,"seat":0,
        "level":1,"events":events,"opening":board});
    let obs: Observation = serde_json::from_value(observation.clone()).unwrap();
    let state = State::replay(&obs).unwrap();
    assert_eq!((state.cards_left,state.stacks[0],state.strikes,state.clue_tokens),(36,2,1,3));
    let sampled: Value = serde_json::from_str(&will_bot_rs::decide_json(
        &json!({"op":"sample","observation":observation,"seed":7723}).to_string()).unwrap()).unwrap();
    let deck: Vec<Identity> = serde_json::from_value(sampled["deck"].clone()).unwrap();
    assert_eq!(deck.len(),46);
    assert!(!deck.contains(&Identity{suit_index:0,rank:1}));
    for seat in 0..2 {
        let own = State::replay(&obs.for_seat(seat,&deck).unwrap()).unwrap();
        assert_eq!(own.cards_left,36);
        assert!(own.hands[seat].iter().all(|&o| own.deck[o].identity.is_none()));
    }
    let mut invalid = observation;
    invalid["opening"]["discards"][0][0] = json!(3);
    assert!(will_bot_rs::decide_json(&invalid.to_string()).is_err());
}

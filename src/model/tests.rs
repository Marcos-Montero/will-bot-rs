use super::*;

pub fn deal(
    variant: Variant,
    players: usize,
    hand_size: usize,
    seat: usize,
) -> (Observation, Vec<Identity>) {
    let mut deck = Vec::new();
    for id in IdentitySet::all(variant).iter() {
        deck.extend(std::iter::repeat_n(id, variant.copies(id).into()));
    }
    let mut events = vec![];
    for (order, id) in deck.iter().enumerate().take(players * hand_size) {
        let owner = order / hand_size;
        let (suit_index, rank) = if owner == seat {
            (-1, -1)
        } else {
            (id.suit_index as i8, id.rank as i8)
        };
        events.push(Event::Draw {
            player_index: owner,
            order,
            suit_index,
            rank,
        });
    }
    (
        Observation {
            opening: None,
            starting_seat: 0,
            variant,
            player_count: players,
            hand_size,
            level: 5,
            seat,
            events,
        },
        deck,
    )
}

#[test]
fn seats_never_receive_own_faces_or_undealt_suffix() {
    for variant in [Variant::Base, Variant::Rainbow] {
        for (players, hand_size) in [(2, 5), (3, 4), (3, 5), (4, 4), (5, 4)] {
            let (obs, deck) = deal(variant, players, hand_size, 0);
            let n = players * hand_size;
            for seat in 0..players {
                let a = obs.for_seat(seat, &deck).unwrap();
                // Change one hidden identity and the order of every future draw.
                let mut other = deck.clone();
                other.swap(seat * hand_size, n);
                other[n..].reverse();
                assert_eq!(a, obs.for_seat(seat, &other).unwrap());
                let state = State::replay(&a).unwrap();
                assert_eq!(state.deck.len(), n);
                assert_eq!(state.turn, 1);
                assert_eq!(
                    state.hands[seat],
                    (seat * hand_size..(seat + 1) * hand_size)
                        .rev()
                        .collect::<Vec<_>>()
                );
                for card in &state.deck {
                    assert_eq!(
                        card.identity,
                        (card.owner != seat).then(|| deck[card.order])
                    );
                }
            }
        }
    }
}

#[test]
fn rainbow_clues_include_positive_and_negative_evidence() {
    let (obs, _) = deal(Variant::Rainbow, 2, 5, 1);
    let mut s = State::replay(&obs).unwrap();
    let red = Clue { kind: 0, value: 0 };
    let green = Clue { kind: 0, value: 2 };
    s.apply(&Event::Clue {
        giver: 0,
        target: 1,
        clue: red,
        list: vec![5, 7],
    })
    .unwrap();
    assert!(s.deck[5].possible.contains(Identity {
        suit_index: 5,
        rank: 4
    }));
    assert!(!s.deck[6].possible.contains(Identity {
        suit_index: 0,
        rank: 4
    }));
    let intersect = s.deck[5]
        .possible
        .intersect(green.possibilities(Variant::Rainbow));
    assert_eq!(intersect.len(), 5);
    assert!(intersect.iter().all(|id| id.suit_index == 5));
    assert_eq!(s.deck[5].clues[0].turn, 1);
    assert_eq!(s.clue_tokens, 7);
}

#[test]
fn rejects_malformed_events_without_committing_the_update() {
    let (mut obs, _) = deal(Variant::Base, 2, 5, 0);
    if let Event::Draw { suit_index, .. } = &mut obs.events[0] {
        *suit_index = 0;
    }
    assert!(State::replay(&obs).is_err());
    let (obs, _) = deal(Variant::Base, 2, 5, 0);
    let mut state = State::replay(&obs).unwrap();
    let before = state.clone();
    for event in [
        Event::Clue {
            giver: 0,
            target: 1,
            clue: Clue { kind: 0, value: 0 },
            list: vec![5],
        },
        Event::Discard {
            player_index: 0,
            order: 0,
            suit_index: 4,
            rank: 4,
            failed: false,
        },
        Event::Play {
            player_index: 1,
            order: 6,
            suit_index: 4,
            rank: 4,
        },
        Event::Turn {
            num: 0,
            current_player_index: 1,
        },
    ] {
        assert!(state.apply(&event).is_err());
        assert_eq!(state, before);
    }
}

#[test]
fn malformed_worker_events_return_an_error_across_supported_levels() {
    let (base, _) = deal(Variant::Rainbow, 3, 4, 0);
    let invalid = vec![
        Event::Draw {
            player_index: 0,
            order: 12,
            suit_index: 5,
            rank: 5,
        },
        Event::Clue {
            giver: usize::MAX,
            target: 1,
            clue: Clue { kind: 1, value: 1 },
            list: vec![4],
        },
        Event::Clue {
            giver: 0,
            target: usize::MAX,
            clue: Clue { kind: 1, value: 1 },
            list: vec![4],
        },
        Event::Clue {
            giver: 0,
            target: 1,
            clue: Clue {
                kind: 0,
                value: 255,
            },
            list: vec![4],
        },
        Event::Clue {
            giver: 0,
            target: 1,
            clue: Clue { kind: 1, value: 1 },
            list: vec![usize::MAX],
        },
        Event::Play {
            player_index: usize::MAX,
            order: 0,
            suit_index: 0,
            rank: 1,
        },
        Event::Discard {
            player_index: 0,
            order: usize::MAX,
            suit_index: 0,
            rank: 2,
            failed: true,
        },
        Event::Discard {
            player_index: 0,
            order: 0,
            suit_index: 255,
            rank: 2,
            failed: true,
        },
        Event::Turn {
            num: usize::MAX,
            current_player_index: usize::MAX,
        },
    ];
    for level in [1, 5, 14] {
        for event in &invalid {
            let mut obs = base.clone();
            obs.level = level;
            obs.events.push(event.clone());
            assert!(
                crate::decide_json(&serde_json::to_string(&obs).unwrap()).is_err(),
                "{event:?}"
            );
        }
    }
}

#[test]
fn another_players_unknown_draw_is_only_accepted_in_lookahead() {
    let obs = Observation {
        opening: None,
        starting_seat: 0,
        variant: Variant::Base,
        level: 1,
        seat: 1,
        player_count: 2,
        hand_size: 5,
        events: vec![],
    };
    let future = Event::Draw {
        player_index: 0,
        order: 0,
        suit_index: -1,
        rank: -1,
    };
    let mut state = State::new(&obs).unwrap();
    assert!(state.apply(&future).is_err());
    assert!(state.deck.is_empty());
    state.apply_hypothetical(&future).unwrap();
    assert!(state.deck[0].identity.is_none());
}

#[test]
fn opening_hints_constrain_only_the_named_cards_without_revealing_hidden_faces() {
    let (mut obs, deck) = deal(Variant::Base, 2, 5, 0);
    obs.opening = Some(serde_json::from_value(serde_json::json!({
        "stacks":vec![0u8; 5],
        "discards":vec![[0u8; 5]; 5],
        "clueTokens":8, "strikes":0,
        "preClues":[
            {"order":0, "clues":[{"type":0,"value":0,"giver":1},{"type":1,"value":1,"giver":1}]},
            {"order":2, "clues":[]}
        ]
    })).unwrap());
    for seat in 0..2 {
        let state = State::replay(&obs.for_seat(seat, &deck).unwrap()).unwrap();
        assert_eq!(state.deck[0].identity, (seat != 0).then_some(deck[0]));
        assert_eq!(state.deck[0].possible.only(), Some(deck[0]));
        assert_eq!(state.deck[0].clues.len(), 2);
        assert!(state.deck[0].clued && state.deck[2].clued);
        assert!(!state.deck[1].clued);
        assert!(state.deck[1].possible.contains(deck[0]));
        assert_eq!((state.clue_tokens, state.turn), (8, 1));
    }
}

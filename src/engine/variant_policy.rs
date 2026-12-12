//! Variant-specific H-Group conventions from focus-possible.js, hanabi-logic.js
//! and interpret-clue.js in Will-Bot 1.12.0.
use super::{beliefs::Game, chop_moves};
use crate::model::{Clue, Event, Identity, IdentitySet, SuitKind, Variant};

pub(super) fn has_pink(variant: Variant) -> bool {
    variant.find_suit(SuitKind::pinkish).is_some()
}

pub(super) fn known_as(
    variant: Variant,
    possible: IdentitySet,
    test: fn(SuitKind) -> bool,
) -> bool {
    !possible.is_empty()
        && possible
            .iter()
            .all(|id| test(variant.suit_kind(id.suit_index)))
}

/// Evaluate position before the literal clue changes the hand's chop or history.
pub(super) fn positional(game: &Game, target: usize, list: &[usize], clue: Clue) -> Option<usize> {
    let state = &game.state;
    let variant = state.variant;
    if list.is_empty() || list.iter().any(|&o| !state.deck[o].clued) {
        return None;
    }
    let hand = &state.hands[target];
    if clue.kind == 1 && has_pink(variant) {
        let slot = *hand.get(usize::from(clue.value.checked_sub(1)?))?;
        let leftmost = *list.iter().max()?;
        let pink = |o: usize| {
            state.deck[o].clues.iter().any(|h| {
                (h.clue.kind == 0
                    && variant
                        .colour_suit_index(h.clue.value)
                        .is_some_and(|suit| variant.suit_kind(suit).pinkish()))
                    || (h.clue.kind == 1 && h.clue.value != clue.value)
            })
        };
        return (list.contains(&slot) && pink(leftmost) && pink(slot)).then_some(slot);
    }
    if clue.kind == 0
        && variant
            .colour_suit_index(clue.value)
            .is_some_and(|suit| variant.suit_has(suit, "Brown"))
    {
        return hand.iter().rev().copied().find(|o| list.contains(o));
    }
    if clue.kind == 0 {
        let special = (0..variant.suits() as u8)
            .find(|&suit| variant.suit_has(suit, "Muddy") || variant.suit_has(suit, "Cocoa"))?;
        let might_be_mud = |o: usize| {
            game.common.thoughts[o]
                .possible
                .iter()
                .any(|id| id.suit_index == special)
        };
        if !might_be_mud(*list.iter().max()?) {
            return None;
        }
        let cards: Vec<_> = hand
            .iter()
            .copied()
            .filter(|o| list.contains(o) && might_be_mud(*o))
            .collect();
        let index = (isize::from(clue.value) - isize::from(state.variant.colour_count()))
            .rem_euclid(cards.len() as isize);
        return Some(cards[index as usize]);
    }
    None
}

pub(super) fn focus_ids(
    variant: Variant,
    clue: Clue,
    positional: bool,
    possible: IdentitySet,
) -> IdentitySet {
    if clue.kind == 1 && !positional {
        return possible.iter().filter(|id| id.rank == clue.value).collect();
    }
    if clue.kind == 0 {
        // find_colour_focus searches the named suit and the rainbow/prism
        // suits. A special rank can receive every colour without changing
        // which suits the H-Group player means by that colour.
        let named = variant.colour_suit_index(clue.value);
        return possible
            .intersect(clue.possibilities(variant))
            .iter()
            .filter(|id| {
                let suit = variant.suit_kind(id.suit_index);
                named == Some(id.suit_index) || suit.rainbowish() || suit.prism()
            })
            .collect();
    }
    possible.intersect(clue.possibilities(variant))
}

/// Save readings depend on the target's load and the cards a clue fills in.
/// Both are evaluated before applying the literal clue.
pub(super) fn chop_saves(
    game: &Game,
    giver: usize,
    target: usize,
    clue: Clue,
    list: &[usize],
    focus: usize,
) -> IdentitySet {
    let s = &game.state;
    let v = s.variant;
    let suits = 0..v.suits() as u8;
    let dark_spectrum = |suit| v.suit_has(suit, "Dark Rainbow") || v.suit_has(suit, "Dark Prism");
    let load_matters = suits.clone().any(|suit| {
        if clue.kind == 1 {
            matches!(clue.value, 3 | 4) && (v.suit_kind(suit).whitish() || dark_spectrum(suit))
        } else {
            v.suit_has(suit, "Brown") || v.suit_has(suit, "Muddy") || v.suit_has(suit, "Cocoa")
        }
    });
    let mud_save_colour = if suits.clone().any(|suit| {
        v.suit_has(suit, "Black") || v.suit_has(suit, "Dark Brown") || v.suit_has(suit, "Dark Pink")
    }) {
        v.suits() as u8 - 2
    } else {
        0
    };
    let loaded = load_matters
        && (s.hands[target].iter().any(|&o| game.common.trash(s, o))
            || super::signals::connectable_simple(game, s.next_player(giver), target, None));
    let possibilities = focus_ids(s.variant, clue, false, game.common.thoughts[focus].possible);
    possibilities
        .iter()
        .filter(|&id| {
            let suit = id.suit_index;
            let brown = v.suit_has(suit, "Brown");
            let muddy = v.suit_has(suit, "Muddy");
            let cocoa = v.suit_has(suit, "Cocoa");
            let black = v.suit_is(suit, "Black");
            if s.is_basic_trash(id) {
                return false;
            }
            if clue.kind == 1 {
                if matches!(id.rank, 3 | 4)
                    && (v.suit_has(suit, "Black") || v.suit_has(suit, "Dark Pink") || loaded)
                {
                    return false;
                }
                return s.is_critical(id) || id.rank == 2;
            }
            if v.critical_rank() == Some(id.rank)
                || id.rank == 5 && !(black || brown || muddy || cocoa)
            {
                return false;
            }
            if black && matches!(id.rank, 2 | 5) {
                let filled = list
                    .iter()
                    .filter(|&&o| {
                        !s.deck[o].clued || s.deck[o].clues.iter().any(|h| h.clue != clue)
                    })
                    .count();
                let bad_rank_touch = s.hands[target].iter().any(|&o| {
                    !list.contains(&o)
                        && !s.deck[o].clued
                        && s.deck[o]
                            .identity
                            .is_some_and(|face| face.rank == id.rank && s.is_basic_trash(face))
                });
                if filled < 2 && !bad_rank_touch {
                    return false;
                }
            }
            if (brown || muddy || cocoa) && loaded {
                return false;
            }
            if dark_spectrum(suit)
                && game.common.hypo_stacks[id.suit_index as usize]
                    != s.max_ranks[id.suit_index as usize]
                && !list.iter().any(|&o| {
                    !s.deck[o].clued
                        && s.deck[o].identity.is_some_and(|c| {
                            c.rank != 5 && !dark_spectrum(c.suit_index) && s.is_critical(c)
                        })
                })
            {
                return false;
            }
            if clue.value != mud_save_colour
                && (cocoa || muddy && !(matches!(id.rank, 2..=4) && s.is_critical(id)))
            {
                return false;
            }
            s.is_critical(id) || (brown || muddy) && id.rank == 2
        })
        .collect()
}

pub(super) fn clued_ones(game: &Game, target: usize) -> Vec<usize> {
    let ones: Vec<_> = game.state.hands[target]
        .iter()
        .copied()
        .filter(|&o| {
            let clues = &game.state.deck[o].clues;
            !clues.is_empty() && clues.iter().all(|h| h.clue == (Clue { kind: 1, value: 1 }))
        })
        .collect();
    chop_moves::ordered_ones_before_clue(game, &ones)
}

pub(super) fn assume_ones(game: &mut Game, target: usize) {
    let state = &game.state;
    let ones = clued_ones(game, target);
    let missing: IdentitySet = (0..state.variant.suits() as u8)
        .map(|suit_index| Identity {
            suit_index,
            rank: 1,
        })
        .filter(|&id| {
            !state.is_basic_trash(id)
                && !state.hands.iter().flatten().any(|&o| {
                    state.deck[o].clued
                        && !ones.contains(&o)
                        && game.players[target].identity(
                            state,
                            o,
                            true,
                            state.deck[o].owner == target,
                        ) == Some(id)
                })
        })
        .collect();
    for &o in ones.iter().take(missing.len()) {
        game.thoughts[o].inferred = game.thoughts[o].inferred.intersect(missing);
    }
}

pub(super) fn pink_trash_fix(
    game: &Game,
    event: &Event,
    focus: usize,
    positional: bool,
) -> Option<(usize, u8, bool)> {
    let Event::Clue { list, clue, .. } = event else {
        return None;
    };
    let s = &game.state;
    if positional
        || clue.kind != 1
        || !has_pink(s.variant)
        || !list.iter().all(|&o| {
            s.deck[o].clues.len() > 1
                && known_as(s.variant, game.thoughts[o].possible, SuitKind::pinkish)
        })
    {
        return None;
    }
    let ranks = (0..s.variant.suits() as u8)
        .filter(|&suit| s.variant.suit_kind(suit).pinkish())
        .map(|suit_index| Identity {
            suit_index,
            rank: clue.value,
        });
    ranks
        .clone()
        .all(|id| chop_moves::trash_identity(game, focus, id))
        .then(|| {
            (
                focus,
                clue.value,
                ranks.into_iter().all(|id| s.is_basic_trash(id)),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Event, Observation};

    // Bob sees the giver's hand; all five of Bob's cards remain masked.
    fn game(variant: Variant, level: u8) -> Game {
        let events = [(2, 2), (3, 1), (0, 2), (0, 3), (2, 5)]
            .into_iter()
            .chain([(-1, -1); 5])
            .enumerate()
            .map(|(order, (suit_index, rank))| Event::Draw {
                player_index: order / 5,
                order,
                suit_index,
                rank,
            })
            .collect();
        Game::replay(&Observation {
            opening: None,
            starting_seat: 0,
            variant,
            level,
            player_count: 2,
            hand_size: 5,
            seat: 1,
            events,
        })
        .unwrap()
    }

    fn clue(g: &mut Game, clue: Clue, orders: &[usize]) {
        g.apply(&Event::Clue {
            giver: 0,
            target: 1,
            clue,
            list: orders.to_vec(),
        })
        .unwrap();
    }

    fn id(suit_index: u8, rank: u8) -> Identity {
        Identity { suit_index, rank }
    }

    #[test]
    fn black_two_and_five_require_two_new_or_filled_cards() {
        for variant in [Variant::Black5, Variant::Black6] {
            let suit = (variant.suits() - 1) as u8;
            let black = Clue {
                kind: 0,
                value: suit,
            };
            for (list, saved) in [(vec![5], false), (vec![5, 9], true)] {
                let mut g = game(variant, 1);
                clue(&mut g, black, &list);
                for rank in [2, 5] {
                    assert_eq!(
                        g.common.thoughts[5].inferred.contains(id(suit, rank)),
                        saved
                    );
                }
            }
        }
    }

    #[test]
    fn brown_colour_on_chop_saves_two_and_five() {
        for variant in [Variant::Brown5, Variant::Brown6] {
            let suit = (variant.suits() - 1) as u8;
            let mut g = game(variant, 1);
            clue(
                &mut g,
                Clue {
                    kind: 0,
                    value: suit,
                },
                &[5],
            );
            let inferred = g.common.thoughts[5].inferred;
            assert!(inferred.contains(id(suit, 2)) && inferred.contains(id(suit, 5)));
            assert!(!inferred.contains(id(suit, 3)));
        }
    }

    #[test]
    fn prism_colour_can_save_only_its_matching_ranks() {
        for variant in [Variant::Prism5, Variant::Prism6] {
            let suit = (variant.suits() - 1) as u8;
            for (colour, saved) in [(2, true), (3, false)] {
                let mut g = game(variant, 1);
                g.state.discard_stacks[suit as usize][2] = 1;
                clue(
                    &mut g,
                    Clue {
                        kind: 0,
                        value: colour,
                    },
                    &[5],
                );
                assert_eq!(g.common.thoughts[5].inferred.contains(id(suit, 3)), saved);
            }
        }
    }

    #[test]
    fn pink_rank_promises_apply_to_inferences_and_keep_literal_possibilities() {
        for variant in [Variant::Pink5, Variant::Pink6] {
            let mut g = game(variant, 2);
            let pink = (variant.suits() - 1) as u8;
            g.state.stacks[0] = 2;
            clue(&mut g, Clue { kind: 1, value: 3 }, &[5]);
            assert_eq!(g.common.thoughts[5].inferred.only(), Some(id(0, 3)));
            assert!(g.common.thoughts[5].possible.contains(id(pink, 1)));
        }
    }

    #[test]
    fn pink_rank_one_promises_successive_ones_without_moving_another_chop() {
        let mut g = game(Variant::Pink5, 4);
        clue(&mut g, Clue { kind: 1, value: 1 }, &[5, 6]);
        for order in [5, 6] {
            assert!(g.common.thoughts[order]
                .inferred
                .iter()
                .all(|i| i.rank == 1));
            assert!(g.common.thoughts[order].possible.contains(id(4, 3)));
        }
        assert!(super::super::chop_moves::ordered_ones(&g, &[5, 6]).is_empty());
    }

    #[test]
    fn white_disallows_a_loaded_three_save() {
        let variant = Variant::White5;
        let mut g = game(variant, 2);
        g.state.discard_stacks[4][2] = 1;
        let rank = Clue { kind: 1, value: 3 };
        let save = |g: &Game| chop_saves(g, 0, 1, rank, &[5], 5).contains(id(4, 3));
        assert!(save(&g));
        clue(&mut g, Clue { kind: 1, value: 1 }, &[8]);
        assert!(!save(&g));
    }

    #[test]
    fn pink_and_brown_tempo_choose_the_promised_slot() {
        for (variant, first, second, focus) in [
            (
                Variant::Pink5,
                Clue { kind: 1, value: 5 },
                Clue { kind: 1, value: 4 },
                6,
            ),
            (
                Variant::Brown5,
                Clue { kind: 0, value: 4 },
                Clue { kind: 0, value: 4 },
                5,
            ),
        ] {
            let mut g = game(variant, 6);
            clue(&mut g, first, &[5, 6, 7]);
            assert_eq!(g.focus(1, &[5, 6, 7], second), Some(focus));
        }
    }
}

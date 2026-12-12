//! H-Group clue safety and the next possible discard. Adapted from Will-Bot
//! JS 1.12.0, conventions/h-group/clue-finder/clue-safe.js (GPL-3.0).
use super::{beliefs::Game, clues::expects_clue, elimination::View};
use crate::model::{Clue, Event, Identity, State};

fn chop(state: &State, view: &View, seat: usize) -> Option<usize> {
    state.hands[seat].iter().rev().copied().find(|&order| {
        let t = &view.thoughts[order];
        !state.deck[order].clued
            && !t.chop_moved
            && t.finesse.is_none()
            && !t.called_to_play
            && !t.gd
    })
}

fn loaded(state: &State, view: &View, seat: usize) -> bool {
    state.hands[seat]
        .iter()
        .any(|&o| view.playable(state, o) || view.trash(state, o))
}

fn certain_loaded(game: &Game, seat: usize) -> bool {
    let view = &game.players[seat];
    game.state.hands[seat].iter().any(|&o| {
        view.trash(&game.state, o)
            || super::play_order::certain_play(game, &game.state, view, seat, o)
    })
}

fn unique_two(state: &State, view: &View, id: Identity) -> bool {
    id.rank == 2
        && state.stacks[usize::from(id.suit_index)] < 2
        && state
            .hands
            .iter()
            .flatten()
            .filter(|&&o| {
                view.identity(state, o, true, view.seat == Some(state.deck[o].owner)) == Some(id)
            })
            .count()
            == 1
}

fn chop_unsafe(game: &Game, giver: usize, seat: usize) -> bool {
    let state = &game.state;
    let owner = &game.players[seat];
    match chop(state, owner, seat) {
        Some(order) => state.deck[order]
            .identity
            .is_some_and(|id| state.is_critical(id) || unique_two(state, &game.players[giver], id)),
        None => state.clue_tokens == 0 && !certain_loaded(game, seat),
    }
}

fn possible_discard(game: &Game, giver: usize, seat: usize, can_intervene: bool) -> Option<usize> {
    let s = &game.state;
    let view = &game.players[giver];
    let order = chop(s, view, seat)?;
    let savable = can_intervene
        && s.deck[order].identity.is_some_and(|id| {
            s.is_critical(id)
                || unique_two(s, view, id)
                || view.hypo_stacks[id.suit_index as usize] + 1 == id.rank
        });
    (!savable).then_some(order)
}

fn finessed(game: &Game, seat: usize) -> Option<usize> {
    game.state.hands[seat]
        .iter()
        .copied()
        .filter(|&o| {
            (game.players[seat].thoughts[o].finesse.is_some()
                || game.players[seat].thoughts[o].called_to_play)
                && !game.players[seat].thoughts[o].hidden
                && game.state.deck[o]
                    .identity
                    .is_some_and(|id| game.state.is_playable(id))
        })
        .min_by_key(|&o| game.common.thoughts[o].finesse.unwrap_or(usize::MAX))
}

fn connectable(game: &Game, start: usize, target: usize) -> bool {
    let mut hypothesis = game.clone();
    let mut seat = start;
    while seat != target {
        let s = &hypothesis.state;
        let view = &hypothesis.players[seat];
        // The reference follows the first identifiable play along the rotation.
        // Its truth test for a forced order falls back to all playables on order 0.
        let forced = finessed(&hypothesis, seat).filter(|&o| o != 0);
        let play = s.hands[seat].iter().copied().find_map(|o| {
            let eligible = forced.map_or_else(
                || super::play_order::certain_play(&hypothesis, s, view, seat, o),
                |f| o == f,
            );
            eligible
                .then(|| view.identity(s, o, true, false).map(|id| (o, id)))
                .flatten()
        });
        let Some((order, id)) = play else {
            return false;
        };
        hypothesis.state.stacks[usize::from(id.suit_index)] += 1;
        hypothesis.state.hands[seat].retain(|&o| o != order);
        seat = hypothesis.state.next_player(seat);
    }
    hypothesis.state.hands[seat].iter().any(|&o| {
        super::play_order::certain_play(
            &hypothesis,
            &hypothesis.state,
            &hypothesis.players[seat],
            seat,
            o,
        )
    })
}

fn project_finesse(game: &mut Game, seat: usize, order: usize) {
    let s = &mut game.state;
    let id = s.deck[order].identity.expect("visible finessed card");
    s.stacks[id.suit_index as usize] = id.rank;
    s.hands[seat].retain(|&o| o != order);
    let old = game.common.thoughts.clone();
    game.common.good_touch(s);
    for view in &mut game.players {
        for (o, public) in game.common.thoughts.iter().enumerate() {
            if old[o] != *public {
                let t = &mut view.thoughts[o];
                t.possible = t.possible.intersect(public.possible);
                t.inferred = public.inferred.intersect(t.possible);
            }
        }
        view.card_elim(s);
        view.good_touch(s);
        view.refresh_links(s);
        view.update_stacks(s, &game.connections.disproved_foci(s));
    }
    game.thoughts.clone_from(&game.players[s.seat].thoughts);
}

fn next_discard(game: &mut Game, giver: usize, start: usize, mut clues: i16) -> (usize, i16) {
    let old_stacks = game.state.stacks.clone();
    let mut seat = game.state.next_player(start);
    let mut cluers = 0;
    while certain_loaded(game, seat) {
        if let Some(order) = finessed(game, seat) {
            project_finesse(game, seat, order);
        } else if clues > cluers {
            cluers += 1;
        }
        // Both thinksTrash and thinksPlayables return arrays. JS treats both
        // arrays as truthy even when empty, increasing the count on each pass.
        clues += 1;
        seat = game.state.next_player(seat);
        if seat == giver {
            game.state.stacks = old_stacks;
            return (seat, cluers);
        }
    }
    let next = game.state.next_player(seat);
    let must_generate = clues == 1
        && next != giver
        && game.state.hands[next].iter().all(|&o| {
            game.common.thoughts[o].touched(game.state.deck[o].clued)
                || game.common.thoughts[o].chop_moved
                || game.state.deck[o]
                    .identity
                    .is_some_and(|id| game.state.is_critical(id))
        })
        && !loaded(&game.state, &game.common, next);
    if (clues == 0 || must_generate) && !chop_unsafe(game, giver, seat) {
        let (following, extra) = next_discard(game, giver, seat, 1);
        seat = following;
        cluers += extra;
    }
    game.state.stacks = old_stacks;
    (seat, cluers)
}

/// Evaluate a legal clue independently of candidate selection.
pub(super) fn inspect(
    game: &Game,
    target: usize,
    clue: Clue,
) -> Result<(bool, Option<usize>), String> {
    let state = &game.state;
    let giver = state.current_player;
    if giver != state.seat
        || target >= state.player_count()
        || target == giver
        || !clue.valid_in(state.variant)
    {
        return Err("invalid clue or target for this observer".into());
    }
    let list = state.touched(target, clue);
    let mut after = game.clone();
    after.apply(&Event::Clue {
        giver,
        target,
        clue,
        list,
    })?;
    Ok(evaluate(game, &after, giver))
}

/// Search from the seat after the giver, on the state after interpreting the
/// clue and advancing waiting connections. The discard feeds the remainder
/// term even for clues that ultimately pass the safety test.
pub(super) fn evaluate(before: &Game, after: &Game, giver: usize) -> (bool, Option<usize>) {
    // find_expected_clue evaluates another seat's hypothetical options
    // without asking recursively whether each hypothetical clue is safe.
    if giver != before.state.seat {
        return (true, None);
    }
    let mut game = after.clone();
    let next = game.state.next_player(giver);
    if game
        .apply(&Event::Turn {
            num: game.state.turn,
            current_player_index: next,
        })
        .is_err()
    {
        return (false, None);
    }
    let clues = game.state.clue_tokens;
    let (seat, cluers) = next_discard(&mut game, giver, giver, clues);
    if seat == giver {
        return (true, None);
    }
    let early = expects_clue(&game, seat);
    let safe = !chop_unsafe(&game, giver, seat) || early;
    if safe || cluers > 0 {
        return (
            true,
            if early {
                None
            } else {
                possible_discard(&game, giver, seat, cluers > 0)
            },
        );
    }
    if !connectable(&game, next, seat) {
        return (false, possible_discard(&game, giver, seat, false));
    }
    let (following, cluers) = next_discard(&mut game, giver, seat, clues);
    if following == giver {
        return (true, None);
    }
    // The pinned implementation uses the first early clue for safety and the
    // second one for suppressing the projected discard.
    let safe = !chop_unsafe(&game, giver, following) || early || cluers > 0;
    let discard = if expects_clue(&game, following) {
        None
    } else {
        possible_discard(&game, giver, following, cluers > 0)
    };
    (safe, discard)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Clue, Observation, Variant};

    #[test]
    fn saving_bobs_five_can_expose_cathys_five_at_zero_tokens() {
        // Upstream level-1.js, "does not give unsafe saves", after Cathy's
        // discard. Hands below are oldest first, as in Finesse's wire history.
        let mut events = Vec::new();
        let bob = [(4, 5), (0, 1), (1, 2), (2, 2), (0, 1)];
        let cathy = [(3, 5), (4, 2), (2, 3), (4, 3), (3, 1)];
        for (seat, hand) in [[(-1, -1); 5], bob, cathy].iter().enumerate() {
            for &(suit_index, rank) in hand {
                events.push(Event::Draw {
                    player_index: seat,
                    order: events.len(),
                    suit_index,
                    rank,
                });
            }
        }
        let mut before = Game::replay(&Observation {
            opening: None,
            starting_seat: 0,
            variant: Variant::Base,
            level: 1,
            player_count: 3,
            hand_size: 5,
            seat: 0,
            events,
        })
        .unwrap();
        before.state.stacks.fill(3);
        before.state.clue_tokens = 1;
        before.early_game = false;
        let mut after = before.clone();
        after
            .apply(&Event::Clue {
                giver: 0,
                target: 1,
                clue: Clue { kind: 1, value: 5 },
                list: vec![5],
            })
            .unwrap();
        assert_eq!(evaluate(&before, &after, 0), (false, Some(10)));
        assert_eq!(before.state.stacks, [3; 5]);
        assert_eq!(after.state.hands[2].len(), 5);
    }
    #[test]
    fn connecting_play_changes_the_next_chop_only_in_the_hypothesis() {
        let hidden = [(-1, -1); 5];
        let bob = [(0, 1), (2, 4), (0, 3), (3, 5), (4, 4)];
        let cathy = [(0, 2), (3, 4), (2, 5), (4, 3), (0, 4)];
        let mut events = Vec::new();
        for (seat, hand) in [hidden, bob, cathy].iter().enumerate() {
            for &(suit_index, rank) in hand {
                events.push(Event::Draw {
                    player_index: seat,
                    order: events.len(),
                    suit_index,
                    rank,
                });
            }
        }
        let mut game = Game::replay(&Observation {
            opening: None,
            starting_seat: 0,
            variant: Variant::Base,
            level: 2,
            player_count: 3,
            hand_size: 5,
            seat: 0,
            events,
        })
        .unwrap();
        let red = |rank| {
            crate::model::IdentitySet::singleton(Identity {
                suit_index: 0,
                rank,
            })
        };
        game.players[1].thoughts[5].inferred = red(1);
        game.players[2].thoughts[10].inferred = red(2);
        assert!(connectable(&game, 1, 2));
        assert_eq!(game.state.stacks[0], 0);
        assert!(!game.players[2].playable(&game.state, 10));
        assert!(chop_unsafe(&game, 0, 2));
        assert_eq!(possible_discard(&game, 0, 2, false), Some(10));
        assert_eq!(possible_discard(&game, 0, 2, true), None);
        // Learning our own copy of the red two means Cathy's is no longer unique.
        game.players[0].thoughts[0].inferred = red(2);
        assert!(!chop_unsafe(&game, 0, 2));
    }
}

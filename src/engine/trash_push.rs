//! H14 Trash Push interpreted from the pre-clue chop. Ported from Will-Bot
//! hanabi-logic.js and clue-interpretation/focus-possible.js (GPL-3.0).
use super::{
    beliefs::Game,
    focus::{Assignment, Kind, Step},
    play_order::saved_elsewhere,
};
use crate::model::{Clue, Identity, IdentitySet};

pub(super) fn focus(game: &Game, target: usize, list: &[usize], clue: Clue) -> Option<usize> {
    if game.level < 14 {
        return None;
    }
    let s = &game.state;
    let hand = &s.hands[target];
    let chop = game.chop(target)?;
    if !list.contains(&chop) {
        return None;
    }
    let useful = game.common.thoughts[chop]
        .possible
        .intersect(clue.possibilities(s.variant))
        .iter()
        .filter(|&id| {
            (clue.kind != 1 || clue.value == id.rank)
                && !s.is_basic_trash(id)
                && !saved_elsewhere(game, &game.common, id, chop)
        })
        .collect::<IdentitySet>();
    if !useful.is_empty() {
        let id = useful.only()?;
        let left =
            s.variant.copies(id) - s.discard_stacks[id.suit_index as usize][id.rank as usize - 1];
        let maybe_ours = s.seat != target
            && s.seat != s.current_player
            && s.hands[s.seat]
                .iter()
                .any(|&o| game.players[s.seat].thoughts[o].possible.contains(id));
        if left != 1 || game.players[target].thoughts[chop].possible.contains(id) && !maybe_ours {
            return None;
        }
    }
    let position = hand.iter().position(|&o| o == chop)?;
    hand[..position].iter().rev().copied().find(|&o| {
        let t = &game.common.thoughts[o];
        !t.touched(s.deck[o].clued) && !t.chop_moved && !list.contains(&o)
    })
}

/// A push must be playable on the recipient's next turn. Each intervening
/// seat can supply one connector. The receiver looks backward through them.
fn path(
    game: &Game,
    giver: usize,
    target: usize,
    focus: usize,
    face: Identity,
    own_finesse: bool,
) -> Option<Vec<Step>> {
    let s = &game.state;
    let mut before = target;
    let mut steps = Vec::new();
    for rank in (s.stacks[face.suit_index as usize] + 1..face.rank).rev() {
        let id = Identity { rank, ..face };
        let count = (before + s.player_count() - giver) % s.player_count();
        let seats = (1..count).rev().map(|d| (giver + d) % s.player_count());
        let excluded = game.connections.ignored_orders(s.turn, id);
        let eligible = |o: usize| o != focus && excluded & (1 << o) == 0;
        let known = seats.clone().find_map(|p| {
            s.hands[p]
                .iter()
                .copied()
                .find(|&o| {
                    let t = &game.thoughts[o];
                    eligible(o)
                        && t.touched(s.deck[o].clued)
                        && t.possible
                            .only()
                            .or(t.rewind_face)
                            .or(t.demonstrated)
                            .or_else(|| t.info_lock.and_then(IdentitySet::only))
                            .or_else(|| t.inferred.only())
                            == Some(id)
                        && s.deck[o].identity.is_none_or(|v| v == id)
                })
                .map(|order| Step {
                    order,
                    id,
                    kind: Kind::Known,
                })
        });
        let playable = || {
            seats.clone().find_map(|p| {
                let mut witness = None;
                let mut linked = 0;
                for &o in &s.hands[p] {
                    let t = &game.thoughts[o];
                    if eligible(o)
                        && t.touched(s.deck[o].clued)
                        && t.inferred.contains(id)
                        && !t.uncertain
                        && (t.finesse.is_some() || t.inferred.iter().all(|i| s.is_playable(i)))
                    {
                        linked |= 1 << o;
                        if s.deck[o].identity == Some(id) {
                            witness.get_or_insert(o);
                        }
                    }
                }
                witness.map(|order| Step {
                    order,
                    id,
                    kind: Kind::Playable(linked),
                })
            })
        };
        let blind = || {
            seats.clone().find_map(|p| {
                if (game.hypothetical || !own_finesse) && p == s.seat {
                    return None;
                }
                let hand = &s.hands[p];
                let prompt = hand
                    .iter()
                    .rev()
                    .copied()
                    .find(|&o| eligible(o) && super::focus::prompt(game, o, id));
                let (order, kind) = if let Some(o) = prompt {
                    (o, Kind::Prompt)
                } else {
                    (
                        hand.iter().copied().find(|&o| {
                            eligible(o)
                                && !game.thoughts[o].touched(s.deck[o].clued)
                                && !game.thoughts[o].chop_moved
                        })?,
                        Kind::Finesse(IdentitySet::singleton(id)),
                    )
                };
                (s.deck[order].identity.is_none_or(|v| v == id)
                    && game.thoughts[order].possible.contains(id))
                .then_some(Step { order, id, kind })
            })
        };
        let own_playable = || {
            if !seats.clone().any(|seat| seat == s.seat) { return None; }
            let ignored = excluded | (1 << focus);
            super::playable_connection::own(game, giver, id, ignored, &s.stacks)
                .map(|(order, linked)| Step { order, id, kind: Kind::Playable(linked) })
        };
        let step = known.or_else(playable).or_else(own_playable).or_else(blind)?;
        before = s.deck[step.order].owner;
        steps.push(step);
    }
    steps.reverse();
    Some(steps)
}

pub(super) fn interpret(
    game: &mut Game,
    giver: usize,
    target: usize,
    focus: usize,
    clue: Clue,
    saved_before: Option<IdentitySet>,
) {
    let s = &game.state;
    let actual = s.deck[focus].identity;
    let paths: Vec<_> = game.thoughts[focus]
        .possible
        .iter()
        // A recipient filters possibilities that the giver already considered
        // duplicates before the clue touched the rest of the hand.
        .filter(|&id| !s.is_basic_trash(id) && saved_before.is_none_or(|saved| !saved.contains(id)))
        .filter_map(|id| {
            let steps = path(game, giver, target, focus, id, actual == Some(id))?;
            Some((id, steps))
        })
        .collect();
    let identities: IdentitySet = paths.iter().map(|(id, _)| *id).collect();
    game.last_clue_matches =
        !identities.is_empty() && actual.is_none_or(|face| identities.contains(face));
    if !game.last_clue_matches {
        if !game.hypothetical {
            game.thoughts[focus].reset = true;
        }
        return;
    }
    let assignment = Assignment {
        giver,
        focus,
        clue,
        ambiguous: paths.len() > 1,
    };
    let mut assigned = 0;
    for (id, steps) in paths {
        let symmetric = actual.is_some_and(|face| face != id);
        game.connections
            .record(&game.state, focus, id, symmetric, &steps, &game.thoughts);
        if !symmetric {
            assignment.apply_path(game, steps, &mut assigned);
        }
    }
    let t = &mut game.thoughts[focus];
    t.inferred = t.possibilities().intersect(identities);
    t.info_lock = Some(t.inferred);
    // resolve_clue only changes the untouched focus's status. It never gives
    // it the current finesse index or the recent-connector GTP exemption.
    t.finesse.get_or_insert(0);
    t.reset = false;
}

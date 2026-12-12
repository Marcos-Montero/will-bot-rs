//! H-Group fix-clues.js, Will-Bot 1.12.0. SPDX-License-Identifier: GPL-3.0-only
use super::{
    beliefs::Game,
    clues::{fix_result, Candidate},
    play_order::saved_elsewhere,
};
use crate::model::{Action, Event, Identity, IdentitySet};
use std::collections::HashMap;

#[derive(Clone, Debug, serde::Serialize)]
pub(super) struct Fix {
    pub action: Action,
    pub order: usize,
    pub direct: bool,
    pub urgent: bool,
    pub trash: bool,
    pub value: f64,
    pub bad: usize,
}

enum Problem {
    WrongInference,
    Duplicate,
}

fn problem(
    game: &Game,
    order: usize,
    face: Identity,
    duplicated: &mut IdentitySet,
) -> Option<Problem> {
    let s = &game.state;
    let me = &game.players[s.seat];
    let card = &me.thoughts[order];
    if super::variant_policy::has_pink(s.variant) {
        if let Some(&next) = super::variant_policy::clued_ones(game, s.deck[order].owner).first() {
            if next != order || s.deck[next].identity.is_some_and(|id| s.is_playable(id)) {
                return None;
            }
        }
    }
    if card.possible.len() == 1
        || card.inferred.is_empty()
        || card.chop_moved
        || card.possible.iter().all(|i| s.is_basic_trash(i))
        || game.connections.symmetric_dependency(order)
        || s.hands[s.seat]
            .iter()
            .any(|&o| me.identity(s, o, true, false) == Some(face))
    {
        return None;
    }
    if !card.inferred.contains(face) && !s.is_playable(face) {
        return Some(Problem::WrongInference);
    }
    if !s.deck[order].clued || card.inferred.len() <= 1 || duplicated.contains(face) {
        return None;
    }
    // visibleFind visits seats in index order and newest cards first in each hand.
    let duplicate = s.hands.iter().flatten().copied().find(|&o| {
        o != order
            && game.common.thoughts[o].touched(s.deck[o].clued)
            && me.identity(s, o, true, s.deck[o].owner == s.seat) == Some(face)
    })?;
    if game.connections.pending_dependency(duplicate) {
        return None;
    }
    *duplicated = duplicated.union(IdentitySet::singleton(face));
    Some(Problem::Duplicate)
}

fn reveals_saved_copy(after: &Game, order: usize, id: Identity) -> bool {
    let s = &after.state;
    let common = &after.common;
    if common
        .links
        .iter()
        .any(|l| l.orders.contains(&order) && l.identities.contains(id))
    {
        return false;
    }
    s.hands.iter().flatten().copied().any(|o| {
        o != order
            && s.deck[o].identity.is_none_or(|face| face == id)
            && common.identity(s, o, false, false) == Some(id)
            && (common.thoughts[o].touched(s.deck[o].clued) || common.thoughts[o].chop_moved)
    })
}

struct Outcome {
    after: Game,
    bad: usize,
    value: f64,
}

fn check(game: &Game, action: Action) -> Option<Outcome> {
    let clue = action.as_clue()?;
    let target = action.target;
    let mut after = game.clone();
    after.rewind_enabled = false;
    let list = game.state.touched(target, clue);
    // check_fixed uses simulate_clue. Its criterion and score both see the
    // interpreted clue before the next player's Turn event updates connections.
    after
        .apply_event(&Event::Clue {
            giver: game.state.seat,
            target,
            clue,
            list,
        })
        .ok()?;
    let (bad, value) = fix_result(game, &after, target, clue)?;
    Some(Outcome { after, bad, value })
}

pub(super) fn find(game: &Game, candidates: &[Candidate]) -> Vec<Fix> {
    let s = &game.state;
    let me = &game.players[s.seat];
    let mut fixes = Vec::new();
    if game.level < 3 || s.clue_tokens == 0 {
        return fixes;
    }
    let mut duplicated = IdentitySet(0);
    for distance in 1..s.player_count() {
        let target = (s.seat + distance) % s.player_count();
        // State.allValidClues enumerates ranks, then colours. The selected
        // save is appended after the valid play clues and can repeat a clue.
        let mut other: Vec<_> = candidates
            .iter()
            .filter(|c| c.action.target == target && c.play)
            .map(|c| c.action)
            .collect();
        other.sort_by_key(|a| (a.kind != 3, a.value));
        if let Some(save) = candidates
            .iter()
            .find(|c| c.action.target == target && c.save)
        {
            other.push(save.action);
        }
        let mut cache: HashMap<Action, Option<Outcome>> = HashMap::new();
        for &order in &s.hands[target] {
            let Some(face) = s.deck[order].identity else {
                continue;
            };
            let Some(issue) = problem(game, order, face, &mut duplicated) else {
                continue;
            };
            let urgent = me.thoughts[order].inferred.iter().all(|id| {
                s.is_playable(id)
                    || id.rank == s.stacks[id.suit_index as usize] + 2
                        && s.hands[s.seat].iter().any(|&o| {
                            me.identity(s, o, true, false)
                                == Some(Identity {
                                    rank: id.rank - 1,
                                    ..id
                                })
                        })
            });
            let direct = s
                .variant
                .direct_clues(face)
                .map(|c| Action::clue(target, c));
            let indirect = other
                .iter()
                .copied()
                .filter(|a| !a.as_clue().unwrap().matches_in(s.variant, face));
            for action in indirect.chain(direct) {
                let Some(outcome) = cache.entry(action).or_insert_with(|| check(game, action))
                else {
                    continue;
                };
                let after = &outcome.after;
                let card = &after.common.thoughts[order];
                let fixed = match issue {
                    Problem::WrongInference if s.is_basic_trash(face) => {
                        card.trash || card.possible.iter().all(|i| s.is_basic_trash(i))
                    }
                    Problem::WrongInference
                        if super::variant_policy::known_as(
                            s.variant,
                            card.possible,
                            crate::model::SuitKind::pinkish,
                        ) =>
                    {
                        card.inferred.contains(face)
                            && card.inferred.iter().all(|id| !s.is_playable(id))
                    }
                    Problem::WrongInference => card.possible.iter().all(|i| !s.is_playable(i)),
                    Problem::Duplicate => {
                        card.possible.len() == 1 && reveals_saved_copy(after, order, face)
                    }
                };
                if !fixed
                    || outcome.bad != 0 && !((s.strikes == 2 || s.is_critical(face)) && urgent)
                {
                    continue;
                }
                let trash = card.possible.iter().all(|id| {
                    s.is_basic_trash(id) || saved_elsewhere(after, &after.common, id, order)
                });
                fixes.push(Fix {
                    action,
                    order,
                    direct: action.as_clue().unwrap().matches_in(s.variant, face),
                    urgent,
                    trash,
                    value: outcome.value,
                    bad: outcome.bad,
                });
            }
        }
    }
    fixes
}

//! Existing playable connectors. A clue can rely on another seat's clued
//! playable even when its owner cannot yet identify its suit.
use super::{beliefs::Game, chop_moves::ordered_ones, elimination::Link};
use crate::model::{Identity, IdentitySet};

pub(super) fn visible_at_stacks(
    game: &Game,
    giver: usize,
    needed: Identity,
    ignored: u64,
    stacks: &[u8],
) -> Option<(usize, u64)> {
    let state = &game.state;
    for distance in 0..state.player_count() {
        let seat = (giver + distance) % state.player_count();
        for &order in &state.hands[seat] {
            if ignored & (1 << order) != 0
                || state.deck[order].identity.is_some_and(|id| id != needed)
            {
                continue;
            }
            if let Some(link) =
                game.common.links.iter().find(|l| {
                    l.promised && l.identities.contains(needed) && l.orders.contains(&order)
                })
            {
                if game.common.links.iter().all(|other| {
                    !other.promised
                        || !other.orders.contains(&order)
                        || other.identities.contains(needed)
                }) {
                    return Some((
                        order,
                        link.orders.iter().fold(0, |mask, &n| mask | (1 << n)),
                    ));
                }
            }
        }
    }
    for distance in 1..state.player_count() {
        let seat = (giver + distance) % state.player_count();
        if game.hypothetical && seat == state.seat {
            continue;
        }
        let mut linked = 0u64;
        let mut witness = None;
        for &order in &state.hands[seat] {
            let t = &game.thoughts[order];
            if ignored & (1 << order) != 0
                || !t.touched(state.deck[order].clued)
                || !t.inferred.contains(needed)
                || t.uncertain
            {
                continue;
            }
            if t.inferred
                .iter()
                .all(|id| stacks[id.suit_index as usize] + 1 == id.rank)
                || t.finesse.is_some()
                || game.common.hypo_plays & (1 << order) != 0
            {
                linked |= 1 << order;
                if witness.is_none() && state.deck[order].identity == Some(needed) {
                    witness = Some(order);
                }
            }
        }
        if linked.count_ones() > 1
            && giver == state.seat
            && state.hands[giver].iter().any(|&o| {
                state.deck[o].clued && game.players[giver].thoughts[o].inferred.contains(needed)
            })
        {
            return None;
        }
        if let Some(o) = witness {
            return Some((o, linked));
        }
    }
    None
}

pub(super) fn own(
    game: &Game,
    giver: usize,
    needed: Identity,
    ignored: u64,
    stacks: &[u8],
) -> Option<(usize, u64)> {
    let state = &game.state;
    if giver == state.seat || game.hypothetical {
        return None;
    }
    let me = &game.players[state.seat];
    let hand = &state.hands[state.seat];
    let playables: Vec<_> = hand
        .iter()
        .copied()
        .filter(|&o| {
            let t = &me.thoughts[o];
            ignored & (1 << o) == 0
                && me
                    .identity(state, o, false, false)
                    .is_none_or(|id| id == needed)
                && (t.finesse.is_some()
                    || (state.deck[o].clued
                        && t.inferred
                            .iter()
                            .all(|id| stacks[usize::from(id.suit_index)] + 1 == id.rank)))
                && (t.inferred.contains(needed)
                    || (t.uncertain
                        && t.possible.contains(needed)
                        && t.finesse_ids.contains(needed)))
        })
        .collect();
    let &leftmost = playables.first()?;
    if me.linked_orders & (1 << leftmost) != 0
        && game.thoughts[leftmost]
            .possible
            .iter()
            .any(|id| !state.is_basic_trash(id) && id.rank > stacks[id.suit_index as usize] + 1)
    {
        return Some((leftmost, 1 << leftmost));
    }
    let chosen = (needed.rank == 1)
        .then(|| ordered_ones(game, &playables).first().copied())
        .flatten()
        .unwrap_or(*playables.last()?);
    Some((chosen, playables.iter().fold(0, |mask, &o| mask | (1 << o))))
}

pub(super) fn assign(game: &mut Game, order: usize, needed: Identity, linked: u64) {
    let state = &game.state;
    let card = &game.thoughts[order];
    let ids = IdentitySet::singleton(needed);
    let inferred = if card.connecting_turn == Some(state.turn) {
        card.inferred.union(ids)
    } else if card.uncertain {
        card.inferred.union(ids.intersect(card.finesse_ids))
    } else if linked.count_ones() == 1 {
        ids
    } else {
        card.inferred
    };

    let newly_uncertain = !card.uncertain
        && card.rewind_face.is_none()
        && state.current_player != state.seat
        && state.deck[order].owner == state.seat
        && state.hands[state.seat].iter().any(|&o| {
            o != order
                && game.players[state.seat].thoughts[o]
                    .possible
                    .contains(needed)
        })
        && card.possible.iter().any(|id| {
            id.suit_index != needed.suit_index
                && id.rank <= game.common.hypo_stacks[id.suit_index as usize] + 1
        });
    if newly_uncertain {
        let mut stacks = state.stacks.clone();
        for &o in &state.hands[state.seat] {
            let t = &game.thoughts[o];
            if t.finesse.is_none() && !t.called_to_play {
                continue;
            }
            if let Some(id) = t
                .possible
                .only()
                .or(t.rewind_face)
                .or_else(|| t.inferred.only())
            {
                let stack = &mut stacks[id.suit_index as usize];
                if *stack + 1 == id.rank {
                    *stack = id.rank;
                }
            }
        }
        let card = &mut game.thoughts[order];
        card.uncertain = true;
        card.finesse_ids = IdentitySet::all(state.variant)
            .iter()
            .filter(|&id| {
                id.rank == stacks[id.suit_index as usize] + 1
                    && id.rank <= state.max_ranks[id.suit_index as usize]
            })
            .collect();
    }
    let card = &mut game.thoughts[order];
    card.inferred = inferred;
    card.connecting_turn = Some(state.turn);
    if linked.count_ones() == 1 {
        return;
    }
    if !game.common.links.iter().any(|l| {
        l.promised
            && l.identities == ids
            && l.orders.iter().fold(0, |mask, &o| mask | (1 << o)) == linked
    }) {
        let orders = game.state.hands[game.state.deck[order].owner]
            .iter()
            .copied()
            .filter(|&n| linked & (1 << n) != 0)
            .collect();
        game.common.links.push(Link {
            orders,
            identities: ids,
            promised: true,
        });
    }
}

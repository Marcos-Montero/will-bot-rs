//! Order, trash and five chop moves. Adapted from Will-Bot 1.12.0
//! h-group/action-helper.js, interpret-play.js and clue-interpretation/interpret-cm.js.
use std::cmp::Reverse;

use super::beliefs::{Game, Thought};
use crate::model::{Clue, Event, Identity, IdentitySet};

pub enum ChopMove {
    Order(usize),
    Clue {
        saved: Vec<usize>,
        trash: Vec<usize>,
    },
}

impl ChopMove {
    /// The five may remove the only useful identities from the chop by
    /// negative information. Check the common possibilities after that clue.
    pub fn valid_after(&self, game: &Game) -> bool {
        match self {
            Self::Clue { saved, trash } if trash.is_empty() => saved.iter().any(|&o| {
                game.thoughts[o]
                    .possible
                    .iter()
                    .any(|id| !trash_identity(game, o, id))
            }),
            _ => true,
        }
    }

    pub fn apply(self, game: &mut Game) {
        match self {
            Self::Order(order) => game.thoughts[order].mark_chop_moved(),
            Self::Clue { saved, trash } => {
                for order in trash {
                    let card = &mut game.thoughts[order];
                    card.inferred = card
                        .possible
                        .iter()
                        .filter(|id| game.state.is_basic_trash(*id))
                        .collect();
                    card.info_lock = Some(card.inferred);
                    card.trash = true;
                }
                for order in saved {
                    let inferred = game.thoughts[order]
                        .inferred
                        .iter()
                        .filter(|&id| !trash_identity(game, order, id))
                        .collect();
                    game.thoughts[order].inferred = inferred;
                    game.thoughts[order].mark_chop_moved();
                }
            }
        }
    }
}

pub(super) fn trash_identity(game: &Game, order: usize, id: Identity) -> bool {
    trash_in_view(&game.state, &game.thoughts, order, id)
}

fn trash_in_view(
    state: &crate::model::State,
    thoughts: &[Thought],
    order: usize,
    id: Identity,
) -> bool {
    state.is_basic_trash(id)
        || state.hands.iter().flatten().any(|&other| {
            let c = &state.deck[other];
            let t = &thoughts[other];
            other != order
                && c.identity.is_none_or(|visible| visible == id)
                && (t.touched(c.clued) || t.chop_moved)
                && t.inferred.only() == Some(id)
        })
}

/// The upstream order_1s tie breaks use physical draw order for starting cards
/// and fresh draws in opposite directions.
pub fn ordered_ones(game: &Game, orders: &[usize]) -> Vec<usize> {
    ordered(game, orders, false)
}

pub fn ordered_ones_before_clue(game: &Game, orders: &[usize]) -> Vec<usize> {
    ordered(game, orders, true)
}

fn ordered(game: &Game, orders: &[usize], before_clue: bool) -> Vec<usize> {
    let mut ones: Vec<_> = orders
        .iter()
        .copied()
        .filter(|&order| {
            let c = &game.state.deck[order];
            (before_clue
                || (!c.clues.is_empty()
                    && game.common.thoughts[order]
                        .possible
                        .iter()
                        .all(|id| id.rank == 1)))
                && c.clues
                    .iter()
                    .all(|r| r.clue == (Clue { kind: 1, value: 1 }))
        })
        .collect();
    ones.sort_by_key(|&order| {
        let c = &game.state.deck[order];
        let t = &game.thoughts[order];
        let fresh = order >= game.state.hand_size * game.state.player_count();
        let moved = t.chop_moved || t.was_chop_moved;
        let age = if moved || t.first_chop || fresh {
            usize::MAX - order
        } else {
            order
        };
        (
            Reverse(c.clues.first().map_or(game.state.turn, |r| r.turn)),
            t.finesse.is_none(),
            t.finesse.unwrap_or(0),
            moved,
            !moved && !t.first_chop,
            !moved && !t.first_chop && !fresh,
            age,
        )
    });
    ones
}

/// The target's hand is recorded before the clue. Copy elimination on the
/// literal clue can establish that the last useful focus identity is elsewhere.
pub(super) struct TrashClue {
    giver: usize,
    target: usize,
    focus: usize,
    useful: IdentitySet,
    saved: Vec<usize>,
    fresh: Vec<usize>,
}

impl TrashClue {
    pub fn before(game: &Game, event: &Event, focus: Option<(usize, bool, bool)>) -> Option<Self> {
        let Event::Clue {giver,target,clue,list} = event else { return None };
        let (focus, _, false) = focus? else { return None };
        let state = &game.state;
        if game.level < 4 || state.in_endgame() || !list.contains(&focus) { return None; }
        let hand = &state.hands[*target];
        let fresh: Vec<_> = list.iter().copied().filter(|&o| !state.deck[o].clued).collect();
        let oldest = hand.iter().rposition(|o| fresh.contains(o))?;
        let saved: Vec<_> = hand[oldest+1..].iter().copied()
            .filter(|&o| !state.deck[o].clued && !game.common.thoughts[o].chop_moved).collect();
        if saved.is_empty() { return None; }
        let useful = game.common.thoughts[focus].possible.intersect(clue.possibilities(state.variant))
            .iter().filter(|&id| (clue.kind != 1 || clue.value == id.rank)
                && !trash_in_view(state, &game.common.thoughts, focus, id)).collect();
        Some(Self { giver:*giver, target:*target, focus, useful, saved, fresh })
    }

    pub fn resolve(self, game: &Game) -> Option<ChopMove> {
        let state = &game.state;
        let useful = self.useful.intersect(game.common.thoughts[self.focus].possible);
        let unseen = game.level >= 14 && useful.only().is_some_and(|id| {
            state.variant.copies(id) - state.discard_stacks[id.suit_index as usize][id.rank as usize - 1] == 1
                && (!game.players[self.target].thoughts[self.focus].possible.contains(id)
                    || self.target != state.seat && self.giver != state.seat
                    && state.hands[state.seat].iter().any(|&o| game.thoughts[o].possible.contains(id)))
        });
        (useful.is_empty() || unseen).then_some(ChopMove::Clue {saved:self.saved,trash:self.fresh})
    }
}

/// Use the pre-event hand: the old chop is lost when the new clue registers,
/// and a played rank one must still be in hand for check_ocm.
pub fn interpret(
    game: &Game,
    event: &Event,
    focus: Option<(usize, bool, bool)>,
) -> Option<ChopMove> {
    let state = &game.state;
    if game.level < 4 {
        return None;
    }
    match (event, focus) {
        (
            Event::Play {
                player_index,
                order,
                rank: 1,
                ..
            }
            | Event::Discard {
                player_index,
                order,
                rank: 1,
                failed: true,
                ..
            },
            _,
        ) => {
            let ordered = ordered_ones(game, state.hands.get(*player_index)?);
            let offset = ordered.iter().position(|o| o == order)?;
            let target = (player_index + offset) % state.player_count();
            (target != *player_index)
                .then(|| game.chop(target))
                .flatten()
                .map(ChopMove::Order)
        }
        (
            Event::Clue {
                target,
                clue: Clue {kind: 1, value: 5},
                list, ..
            },
            Some((_, _, false)),
        ) if !state.in_endgame() && !game.early_game => {
            let hand = &state.hands[*target];
            let fresh: Vec<_> = list
                .iter()
                .copied()
                .filter(|&o| !state.deck[o].clued)
                .collect();
            let chop = game.chop(*target)?;
            let chop_index = hand.iter().position(|&o| o == chop)?;
            let left = hand[..=chop_index]
                .iter()
                .rposition(|o| fresh.contains(o))?;
            let distance = hand[left..chop_index]
                .iter()
                .filter(|&&o| !state.deck[o].clued)
                .count();
            if distance == 1 {
                Some(ChopMove::Clue {
                    saved: vec![chop],
                    trash: vec![],
                })
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Snapshot the common information *before* a tempo clue. After interpreting
/// the clue its value depends on how much the hypothetical stacks increased.
pub struct Tempo {
    focus: usize,
    target: usize,
    newly_clued: Vec<usize>,
    prior_trash: IdentitySet,
    stacks: Vec<u8>,
    unknown: u32,
    old_blind: u64,
    can_prompt: IdentitySet,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TempoResult {
    ChopMoved,
    Stall,
    NoChop,
}

impl Tempo {
    pub fn before(
        game: &Game,
        event: &Event,
        focus: Option<(usize, bool, bool)>,
        trash_move: bool,
    ) -> Option<Self> {
        let Event::Clue {
            target, list, clue, ..
        } = event
        else {
            return None;
        };
        let (focus, _, _) = focus?;
        let state = &game.state;
        if (!trash_move && (state.level < 6 || state.player_count() < 3)) || state.in_endgame() {
            return None;
        }
        let common = &game.common;
        let hand = &state.hands[*target];
        if hand.iter().all(|&o| common.thoughts[o].touched(state.deck[o].clued) || common.thoughts[o].chop_moved)
            && !hand.iter().any(|&o| common.playable(state,o) || common.trash(state,o)) {
            return None;
        }
        let newly_clued: Vec<_> = list
            .iter()
            .copied()
            .filter(|&o| !state.deck[o].clued)
            .collect();
        let prior_trash = clue
            .possibilities(state.variant)
            .iter()
            .filter(|&id| trash_in_view(state, &common.thoughts, focus, id))
            .collect();
        let can_prompt = IdentitySet::all(state.variant)
            .iter()
            .filter(|&id| {
                let prompt = state.hands[*target].iter().copied().find(|&o| {
                    let t = &common.thoughts[o];
                    let c = &state.deck[o];
                    c.clued
                        && t.possible.contains(id)
                        && t.info_lock.is_none_or(|s| s.contains(id))
                        && t.inferred.only().is_none_or(|i| i == id)
                        && c.clues
                            .iter()
                            .any(|record| record.clue.matches_in(state.variant, id))
                });
                prompt.is_none_or(|order| order == focus)
            })
            .collect();
        let old_blind = state
            .hands
            .iter()
            .flatten()
            .filter(|&&o| common.thoughts[o].finesse.is_some())
            .fold(0, |mask, &order| mask | (1 << order));
        Some(Self {
            focus,
            target: *target,
            newly_clued,
            prior_trash,
            stacks: common.hypo_stacks.clone(),
            unknown: common.unknown_plays.count_ones(),
            old_blind,
            can_prompt,
        })
    }

    pub fn apply(&self, game: &mut Game, partial_stall: bool) -> Option<TempoResult> {
        let state = &game.state;
        let common = &mut game.common;
        // The literal clue may identify a unique copy in a different slot,
        // eliminating the last useful possibility on a newly touched card.
        if self.newly_clued.iter().any(|&o| {
            !common.thoughts[o]
                .possible
                .subtract(self.prior_trash)
                .is_empty()
        }) {
            return None;
        }
        let score = |stacks: &[u8], unknown: u32| {
            stacks.iter().map(|&x| u32::from(x)).sum::<u32>() + unknown
        };
        if common
            .hypo_stacks
            .iter()
            .zip(&self.stacks)
            .any(|(after, before)| after < before)
            || score(&common.hypo_stacks, common.unknown_plays.count_ones())
                != score(&self.stacks, self.unknown) + 1
        {
            return None;
        }
        if common.unknown_plays & (1 << self.focus) == 0
            && state.deck[self.focus]
                .identity
                .is_some_and(|id| common.hypo_stacks[usize::from(id.suit_index)] < id.rank)
        {
            return None;
        }
        let focused = &common.thoughts[self.focus];
        if super::variant_policy::known_as(
            state.variant,
            focused.possible,
            crate::model::SuitKind::pinkish,
        ) || super::variant_policy::known_as(
            state.variant,
            focused.possible,
            crate::model::SuitKind::brownish,
        ) {
            return None;
        }
        if focused.inferred.intersect(self.can_prompt).is_empty()
            && focused.inferred.only().is_none_or(|id| id.rank != 5)
        {
            return None;
        }
        if state
            .hands
            .iter()
            .flatten()
            .any(|&o| common.thoughts[o].finesse.is_some() && self.old_blind & (1 << o) == 0)
        {
            return None;
        }
        let Some(chop) = state.hands[self.target].iter().rev().copied().find(|&o| {
            !common.thoughts[o].touched(state.deck[o].clued) && !common.thoughts[o].chop_moved
        }) else {
            return Some(TempoResult::NoChop);
        };
        // The literal and play inferences survive when some observers see a
        // stall, but the table cannot infer a common chop move.
        if partial_stall {
            return Some(TempoResult::Stall);
        }
        let inferred = common.thoughts[chop]
            .inferred
            .iter()
            .filter(|&id| {
                !state.is_basic_trash(id)
                    && !state.hands.iter().flatten().any(|&o| {
                        o != chop
                            && common.thoughts[o].inferred.only() == Some(id)
                            && state.deck[o].identity.is_none_or(|c| c == id)
                            && (state.deck[o].clued
                                || common.thoughts[o].finesse.is_some()
                                || common.thoughts[o].chop_moved)
                    })
            })
            .collect();
        common.thoughts[chop].inferred = inferred;
        common.thoughts[chop].mark_chop_moved();
        Some(TempoResult::ChopMoved)
    }
}

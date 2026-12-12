//! Bounded search for the maximum still attainable score. Mirrors the arrangement,
//! weighted draw and convention-action phases of Will-Bot's shared/endgame.js.
mod optimistic;

use super::{
    beliefs::Game,
    clues::{self, Candidate},
};
use crate::model::{Action, Event, Identity, IdentitySet, State};
use std::{cell::RefCell, collections::HashMap};
use web_time::{Duration, Instant};

type Pool = Vec<(Identity, u8)>;
#[derive(Clone)]
struct Arrangement {
    weight: u64,
    deck: Vec<Identity>,
    remaining: Pool,
}
enum Deals {
    Known(Vec<Identity>),
    Weighted(Vec<Group>),
}
struct Group {
    trash_mask: u8,
    property_index: Option<u16>,
    weight: u64,
    arrangements: Vec<Arrangement>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SearchMove {
    Physical(Action),
    UnspecifiedClue,
}

impl SearchMove {
    fn choice(self, state: &State) -> Option<Action> {
        match self {
            Self::Physical(action) if action.kind < 2 => Some(action),
            // take-action resolves a clue to best play, best stall or any
            // legal clue. Provide the physical fallback for the caller.
            _ => {
                let actions = state.legal_actions();
                (1..state.player_count()).find_map(|offset| {
                    let target = (state.seat + offset) % state.player_count();
                    actions
                        .iter()
                        .copied()
                        .find(|a| a.kind >= 2 && a.target == target)
                })
            }
        }
    }
}


pub(crate) trait SearchGame: Clone {
    fn state(&self) -> &State;
    fn state_mut(&mut self) -> &mut State;
    fn views(&self) -> &[super::elimination::View];
    fn common(&self) -> &super::elimination::View;
    fn search_clues(&self) -> Vec<Action>;
    fn search_discards(&self, deck: &[Identity]) -> Vec<Action>;
    fn search_apply(&mut self, event: &Event) -> Result<(), String>;
    fn search_project(&mut self, event: &Event) -> Result<(), String>;
    fn search_possible(&self, order: usize) -> IdentitySet;
    fn search_playable(&self, seat: usize, order: usize) -> bool;
    fn prepare_search(&mut self) {}
    fn search_stall(&self) -> Option<Action> { SearchMove::UnspecifiedClue.choice(self.state()) }
    fn resolve_hint(&self, hint: Action) -> Option<Action> { Some(hint) }
}

impl SearchGame for Game {
    fn state(&self) -> &State { &self.state }
    fn state_mut(&mut self) -> &mut State { &mut self.state }
    fn views(&self) -> &[super::elimination::View] { &self.players }
    fn common(&self) -> &super::elimination::View { &self.common }
    fn search_possible(&self, order: usize) -> IdentitySet { self.thoughts[order].possible }
    fn search_playable(&self, seat: usize, order: usize) -> bool { self.players[seat].playable(&self.state, order) }
    fn search_clues(&self) -> Vec<Action> { clues::all_actions(&clues::candidates(self)) }
    fn search_apply(&mut self, event: &Event) -> Result<(),String> { self.apply(event) }
    fn search_project(&mut self, event: &Event) -> Result<(),String> { self.project_endgame_event(event) }
    fn prepare_search(&mut self) { self.rewind_enabled = false; }
    fn resolve_hint(&self, hint: Action) -> Option<Action> { SearchMove::Physical(hint).choice(self.state()) }
    fn search_discards(&self, deck: &[Identity]) -> Vec<Action> {
        let s=&self.state;
        let actor=s.current_player;
        let hand=&s.hands[actor];
            let expected = hand
                .iter()
                .copied()
                .find(|&o| {
                    self.trash(o)
                        && (self.common.thoughts[o].touched(s.deck[o].clued)
                            || self.common.thoughts[o].chop_moved)
                })
                .or_else(|| {
                    hand.iter().rev().copied().find(|&o| {
                        !self.common.thoughts[o].touched(s.deck[o].clued)
                            && !self.common.thoughts[o].chop_moved
                    })
                });
            let discard =
                super::signals::positional_for(self, actor, expected.unwrap_or(usize::MAX))
                    .or_else(|| {
                        let selected = expected
                            .filter(|&o| o != 0)
                            .or_else(|| hand.iter().copied().find(|&o| s.is_basic_trash(deck[o])));
                        selected.map(Action::discard)
                    });

        discard.into_iter().collect()
    }
}

/// Transpositions use the observer's player models, held order, physical
/// assignment and recent turn, as in Game.hash in the reference solver.
#[derive(PartialEq, Eq, Hash)]
struct Position {
    hands: Vec<Vec<usize>>,
    deck: Vec<Identity>,
    beliefs: Vec<IdentitySet>,
    last_action: Vec<Event>,
    player: usize,
    clues: i16,
    turn: usize,
}

impl Position {
    fn new(game: &impl SearchGame, deck: &[Identity]) -> Self {
        let s = game.state();
        let last = s
            .history
            .iter()
            .rposition(|event| {
                matches!(
                    event,
                    Event::Play { .. } | Event::Discard { .. } | Event::Clue { .. }
                )
            })
            .unwrap_or(s.history.len());
        Self {
            hands: s.hands.clone(),
            deck: deck.to_vec(),
            beliefs: game.views()
                .iter()
                .chain(std::iter::once(game.common()))
                .flat_map(|view| view.thoughts.iter().map(|t| t.inferred))
                .collect(),
            last_action: s.history[last..].to_vec(),
            player: s.current_player,
            clues: s.clue_tokens,
            turn: s.turn,
        }
    }
}

struct Search {
    start: Instant,
    budget: Duration,
    goal: u8,
    optimistic: RefCell<HashMap<optimistic::World, bool>>,
    evaluated: RefCell<HashMap<Position, f64>>,
}

impl Search {
    fn time(&self) -> Option<()> {
        (self.start.elapsed() < self.budget).then_some(())
    }

    /// Condition on all exact identities; a conflicting convention inference is
    /// released as a group when the available copies cannot support all of it.
    fn arrange(&self, game: &impl SearchGame) -> Option<Deals> {
        let s = game.state();
        let mut deck: Vec<_> = s.deck.iter().map(|card| card.identity).collect();
        let hand = &s.hands[s.seat];
        let me = &game.views()[s.seat];
        let mut slots = Vec::new();
        let mut conventions: Vec<(Identity, Vec<usize>)> = Vec::new();
        for &order in hand {
            deck[order] = me.identity(s, order, false, false);
            if deck[order].is_some() {
                continue;
            }
            if let Some(id) = me.identity(s, order, true, false) {
                if let Some((_, orders)) = conventions.iter_mut().find(|(face, _)| *face == id) {
                    orders.push(order);
                } else {
                    conventions.push((id, vec![order]));
                }
            } else {
                slots.push(order);
            }
        }
        // Conflicting conventional identities are released together, in the
        // order their groups first appeared after the naturally unknown slots.
        for (id, orders) in conventions {
            let known = deck.iter().filter(|face| **face == Some(id)).count();
            if known + orders.len() <= usize::from(s.variant.copies(id)) {
                for order in orders {
                    deck[order] = Some(id);
                }
            } else {
                slots.extend(orders);
            }
        }
        let mut pool = Vec::new();
        for id in IdentitySet::all(s.variant).iter() {
            let known = deck.iter().filter(|face| **face == Some(id)).count();
            let missing = usize::from(s.variant.copies(id)).checked_sub(known)?;
            if missing > 0 {
                pool.push((id, missing as u8));
            }
        }
        if pool
            .iter()
            .filter(|&&(id, n)| n == s.variant.copies(id) && !s.is_basic_trash(id))
            .count()
            > 2
        {
            return None;
        }
        let mut groups = Vec::new();
        if pool.iter().map(|(_, n)| usize::from(*n)).sum::<usize>() != s.cards_left + slots.len() {
            return None;
        }
        if slots.is_empty() && s.cards_left == 0 {
            return Some(Deals::Known(deck.into_iter().collect::<Option<_>>()?));
        }
        self.arrange_slot(
            game,
            &slots,
            &mut deck,
            &mut pool,
            0,
            1,
            slots.len(),
            &mut groups,
        )?;
        Some(Deals::Weighted(groups))
    }

    #[allow(clippy::too_many_arguments)]
    fn arrange_slot(
        &self,
        game: &impl SearchGame,
        slots: &[usize],
        deck: &mut [Option<Identity>],
        pool: &mut Pool,
        trash: u8,
        weight: u64,
        num_slots: usize,
        groups: &mut Vec<Group>,
    ) -> Option<()> {
        self.time()?;
        let Some((&order, rest)) = slots.split_first() else {
            let index = groups
                .iter()
                .position(|g| g.trash_mask == trash)
                .unwrap_or_else(|| {
                    groups.push(Group {
                        trash_mask: trash,
                        property_index: property_index(trash, num_slots),
                        weight: 0,
                        arrangements: vec![],
                    });
                    groups.len() - 1
                });
            let group = &mut groups[index];
            group.weight += weight;
            if trash == 0 || group.arrangements.len() < 3 {
                group.arrangements.push(Arrangement {
                    weight,
                    deck: deck.iter().copied().collect::<Option<_>>()?,
                    remaining: pool
                        .iter()
                        .copied()
                        .filter(|(_, count)| *count > 0)
                        .collect(),
                });
            }
            return Some(());
        };
        for i in 0..pool.len() {
            let (id, n) = pool[i];
            if n == 0 || !game.search_possible(order).contains(id) {
                continue;
            }
            deck[order] = Some(id);
            pool[i].1 -= 1;
            self.arrange_slot(
                game,
                rest,
                deck,
                pool,
                (trash << 1) | u8::from(game.state().is_basic_trash(id)),
                weight * u64::from(n),
                num_slots,
                groups,
            )?;
            pool[i].1 += 1;
            deck[order] = None;
        }
        Some(())
    }

    fn exhausted(&self, s: &State, deck: &[Identity]) -> bool {
        let gap = usize::from(self.goal.saturating_sub(s.score()));
        if s.ended() || s.max_score() < self.goal || s.pace() < 0 {
            return true;
        }
        let Some(left) = s.endgame_turns else {
            return false;
        };
        let mut useful_turns = 0;
        for i in 0..left {
            let hand = &s.hands[(s.current_player + i) % s.player_count()];
            let mut useful = false;
            let mut must_play = IdentitySet(0);
            for &order in hand {
                let id = deck[order];
                if s.is_basic_trash(id) {
                    continue;
                }
                useful = true;
                if usize::from(s.variant.copies(id) - s.base_count(id))
                    == hand.iter().filter(|&&o| deck[o] == id).count()
                {
                    must_play = must_play.union(IdentitySet::singleton(id));
                }
            }
            if must_play.len() > 1 {
                return true;
            }
            useful_turns += usize::from(useful);
        }
        useful_turns < gap
            || !Self::final_round_possible(
                s,
                deck,
                &mut s.stacks.clone(),
                s.current_player,
                left,
                gap,
            )
    }

    /// Even a player who could see every face cannot reach the target when the
    /// last round's remaining actors cannot play the suits in sequence.
    fn final_round_possible(
        state: &State,
        deck: &[Identity],
        stacks: &mut [u8],
        actor: usize,
        turns: usize,
        gap: usize,
    ) -> bool {
        if gap == 0 {
            return true;
        }
        if gap > turns {
            return false;
        }
        let next = state.next_player(actor);
        let mut tried = IdentitySet(0);
        for &order in &state.hands[actor] {
            let id = deck[order];
            let suit = usize::from(id.suit_index);
            if tried.contains(id) || id.rank != stacks[suit] + 1 {
                continue;
            }
            tried = tried.union(IdentitySet::singleton(id));
            stacks[suit] += 1;
            let won = Self::final_round_possible(state, deck, stacks, next, turns - 1, gap - 1);
            stacks[suit] -= 1;
            if won {
                return true;
            }
        }
        turns > gap && Self::final_round_possible(state, deck, stacks, next, turns - 1, gap)
    }

    fn trivial(&self, game: &impl SearchGame, deck: &[Identity]) -> Option<Action> {
        let s = game.state();
        let turns = s.endgame_turns?;
        if usize::from(self.goal - s.score()) > turns {
            return None;
        }
        let mut stacks = s.stacks.clone();
        let mut first = None;
        for offset in 0..turns {
            let seat = (s.current_player + offset) % s.player_count();
                        let mut possible = s.hands[seat]
                .iter()
                .copied()
                .filter(|&o| game.search_playable(seat, o));
            let Some(order) = possible.next() else {
                continue;
            };
            let id = deck[order];
            if possible.next().is_some() || stacks[id.suit_index as usize] + 1 != id.rank {
                return None;
            }
            if offset == 0 {
                first = Some(Action::play(order));
            }
            stacks[id.suit_index as usize] = id.rank;
        }
        if stacks.iter().sum::<u8>() != self.goal {
            return None;
        }
        first.or_else(|| {
            s.hands[s.current_player]
                .last()
                .copied()
                .filter(|_| s.clue_tokens < 8)
                .map(Action::discard)
        })
    }

    fn plays(game: &impl SearchGame) -> impl Iterator<Item = Action> + '_ {
        let s = game.state();
        s.hands[s.current_player]
            .iter()
            .copied()
            .filter(|&o| game.search_playable(s.current_player, o))
            .map(Action::play)
    }

    fn moves(&self, game: &impl SearchGame, deck: &[Identity], clues: &[Action]) -> Vec<SearchMove> {
        let s = game.state();
        let mut moves: Vec<_> = Self::plays(game).collect();
        let stalled = s
            .history
            .iter()
            .rev()
            .take_while(|e| !matches!(e, Event::Play { .. } | Event::Discard { .. }))
            .filter(|e| matches!(e, Event::Clue { .. }))
            .count();
        let can_clue = s.clue_tokens > 0 && stalled <= s.player_count();
        let hints = if can_clue {
            clues.to_vec()
        } else {
            Vec::new()
        };
        let pass = can_clue && hints.is_empty();
        moves.extend(hints);
        if s.pace() > 0 {
            for action in game.search_discards(deck) {
                if (action.kind == 0 || s.clue_tokens < 8) && !moves.contains(&action) {
                    moves.push(action);
                }
            }
        }
        let mut moves: Vec<_> = moves.into_iter().map(SearchMove::Physical).collect();
        if pass {
            moves.push(SearchMove::UnspecifiedClue);
        }
        moves
    }

    fn value(&self, game: &impl SearchGame, deck: &mut Vec<Identity>, pool: &mut Pool) -> Option<f64> {
        self.time()?;
        let s = game.state();
        if s.score() == self.goal {
            return Some(1.0);
        }
        if self.trivial(game, deck).is_some() {
            return Some(1.0);
        }
        if self.exhausted(s, deck)
            || (pool.iter().any(|(_, n)| *n > 0)
                && pool
                    .iter()
                    .all(|(id, n)| *n == 0 || s.is_critical(*id) && id.rank != 5))
        {
            return Some(0.0);
        }
        let position = Position::new(game, deck);
        if let Some(rate) = self.evaluated.borrow().get(&position) {
            return Some(*rate);
        }
        let mut best: f64 = 0.0;
        let mut plays = 0;
        for action in Self::plays(game) {
            plays += 1;
            best = best.max(self.after(game, deck, pool, SearchMove::Physical(action))?);
            if best >= 1.0 {
                self.evaluated.borrow_mut().insert(position, best);
                return Some(best);
            }
        }
        let clue_winnable = s.clue_tokens > 0
            && optimistic::World::from_state(s, deck, pool).after(
                s,
                SearchMove::UnspecifiedClue,
                None,
                self,
            )?;
        let hints = if clue_winnable {
            game.search_clues()
        } else {
            Vec::new()
        };
        for action in self.moves(game, deck, &hints).into_iter().skip(plays) {
            best = best.max(self.after(game, deck, pool, action)?);
            if best >= 1.0 {
                break;
            }
        }
        self.evaluated.borrow_mut().insert(position, best);
        Some(best)
    }

    fn after(
        &self,
        game: &impl SearchGame,
        deck: &mut Vec<Identity>,
        pool: &mut Pool,
        action: SearchMove,
    ) -> Option<f64> {
        self.time()?;
        let state = game.state();
        let world = optimistic::World::from_state(state, deck, pool);
        let draws = matches!(action, SearchMove::Physical(a) if a.kind < 2) && state.cards_left > 0;
        if !draws && !world.after(state, action, None, self)? {
            return Some(0.0);
        }
        let SearchMove::Physical(action) = action else {
            // endgame.js advances the turn without creating any clue or
            // modifying a belief when no convention clue was available.
            let mut next = game.clone();
            {
                let state = next.state_mut();
                state.clue_tokens -= 1;
                state.turn += 1;
                state.current_player = state.next_player(state.current_player);
                if let Some(turns) = &mut state.endgame_turns {
                    *turns -= 1;
                }
            }
            return self.value(&next, deck, pool);
        };
        if action.kind >= 2 || game.state().cards_left == 0 {
            let next = advance(game, action, deck)?;
            return self.value(&next, deck, pool);
        }
        let total: f64 = pool.iter().map(|(_, n)| f64::from(*n)).sum();
        if total == 0.0 {
            return None;
        }
        let mut expected = 0.0;
        for i in 0..pool.len() {
            let (id, n) = pool[i];
            if n == 0 || !world.after(state, SearchMove::Physical(action), Some(i), self)? {
                continue;
            }
            deck.push(id);
            pool[i].1 -= 1;
            let next = advance(game, action, deck)?;
            expected += self.value(&next, deck, pool)? * f64::from(n) / total;
            pool[i].1 += 1;
            deck.pop();
        }
        Some(expected.min(1.0))
    }
}

/// Advance one branch of the observer's planning model. The assigned hand
/// and draw are hypotheses local to this branch. Other actors make plays
/// using the beliefs the observer attributes to them.
fn advance<G: SearchGame>(game: &G, action: Action, deck: &[Identity]) -> Option<G> {
    let mut next = game.clone();
    let s = game.state();
    let actor = s.current_player;
    let event = if let Some(clue) = action.as_clue() {
        let mut list = s.touched(action.target, clue);
        list.sort_unstable();
        Event::Clue {
            giver: actor,
            target: action.target,
            clue,
            list,
        }
    } else {
        let order = action.target;
        let Identity { suit_index, rank } = deck[order];
        if action.kind == 0 && s.is_playable(deck[order]) {
            Event::Play {
                player_index: actor,
                order,
                suit_index,
                rank,
            }
        } else {
            Event::Discard {
                player_index: actor,
                order,
                suit_index,
                rank,
                failed: action.kind == 0,
            }
        }
    };
    next.search_apply(&event).ok()?;
    if next.state().ended() || next.state().score() == next.state().max_score() {
        return Some(next);
    }
    if action.kind < 2 {
        next.search_project(&Event::Turn {
            num: s.turn,
            current_player_index: actor,
        })
        .ok()?;
    }
    if action.kind < 2 && s.cards_left > 0 {
        let order = s.deck.len();
        let id = *deck.get(order)?;
        next.search_project(&Event::Draw {
            player_index: actor,
            order,
            suit_index: id.suit_index as i8,
            rank: id.rank as i8,
        })
        .ok()?;
    }
    next.state_mut().project_endgame_actor(s.next_player(actor));
    Some(next)
}

/// Object.values iterates canonical decimal property names first. The JS keys
/// are concatenated zero-based trash-slot indices, so "03" is not an index.
fn property_index(mask: u8, slots: usize) -> Option<u16> {
    let mut value = None;
    for i in 0..slots {
        if mask & (1 << (slots - i - 1)) != 0 {
            if value == Some(0) {
                return None;
            }
            value = Some(value.unwrap_or(0) * 10 + i as u16);
        }
    }
    value
}

fn representatives(mut groups: Vec<Group>) -> Vec<(Arrangement, f64)> {
    let total: f64 = groups.iter().map(|g| g.weight as f64).sum();
    groups.sort_by_key(|g| g.property_index.unwrap_or(u16::MAX));
    // Upstream starts with the entire no-trash array. Subsequent push calls
    // also change that array before its own turn in Object.values.
    let mut selected: Vec<_> = groups
        .iter()
        .find(|g| g.trash_mask == 0)
        .into_iter()
        .flat_map(|g| g.arrangements.iter().cloned())
        .map(|a| {
            let p = a.weight as f64 / total;
            (a, p)
        })
        .collect();
    for group in groups {
        if group.trash_mask == 0 {
            let count = selected.len().min(3);
            let weight = selected.iter().map(|(_, p)| p).sum::<f64>() / count as f64;
            let reps: Vec<_> = selected
                .iter()
                .take(count)
                .map(|(a, _)| (a.clone(), weight))
                .collect();
            selected.extend(reps);
        } else {
            let weight = group.weight as f64 / (total * group.arrangements.len() as f64);
            selected.extend(group.arrangements.into_iter().map(|a| (a, weight)));
        }
    }
    selected
}

/// Timeout, contradictory beliefs and zero winning probability all resume
/// H-Group's ordinary decision path. No partially explored move is returned.
pub(super) fn solve(game: &Game, budget_ms: u64, candidates: &[Candidate]) -> Option<Action> {
    if !game.state.in_endgame() || usize::from(game.state.max_score() - game.state.score()) > game.state.variant.suits() + 1 {
        return None;
    }
    solve_policy(game, budget_ms, &clues::all_actions(candidates))
}

pub(crate) fn solve_policy(game: &impl SearchGame, budget_ms: u64, candidates: &[Action]) -> Option<Action> {
    let state = game.state();
    let goal = state.max_score();
    let needed = usize::from(goal - state.score());
    if needed == 0
        || !state.in_endgame()
        || state.pace() < 0
        || state.endgame_turns.is_some_and(|n| n < needed)
    {
        return None;
    }
    let search = Search {
        start: Instant::now(),
        budget: Duration::from_millis(budget_ms),
        goal,
        optimistic: Default::default(),
        evaluated: Default::default(),
    };
    let deals = match search.arrange(game)? {
        Deals::Known(deck) => {
            // With a fully deduced hand and an empty deck, winnable checks
            // the forced finish before its first deadline check.
            if let Some(action) = search.trivial(game, &deck) {
                return Some(action);
            }
            vec![(
                Arrangement {
                    weight: 1,
                    deck,
                    remaining: Vec::new(),
                },
                1.0,
            )]
        }
        Deals::Weighted(groups) => representatives(groups),
    };

    let mut votes: Vec<(SearchMove, f64)> = Vec::new();
    for (mut arrangement, weight) in deals {
        search.time()?;
        if search.exhausted(state, &arrangement.deck) {
            continue;
        }
        let mut hypothetical = game.clone();
        hypothetical.prepare_search();
        for &order in &state.hands[state.seat] {
            hypothetical.state_mut()
                .assign_for_search(order, arrangement.deck[order])
                .ok()?;
        }
        let mut best_moves = Vec::new();
        let mut best: f64 = 0.0;
        for action in search.moves(&hypothetical, &arrangement.deck, candidates) {
            let rate = search.after(
                &hypothetical,
                &mut arrangement.deck,
                &mut arrangement.remaining,
                action,
            )?;
            if rate > best {
                best = rate;
                best_moves.clear();
            }
            if rate > 0.0 && (rate - best).abs() < 1e-12 {
                best_moves.push(action);
            }
            if rate >= 1.0 {
                break;
            }
        }
        for action in best_moves {
            if let Some((_, rate)) = votes.iter_mut().find(|(a, _)| *a == action) {
                *rate += best * weight;
            } else {
                votes.push((action, best * weight));
            }
        }
    }
    search.time()?;
    votes
        .into_iter()
        .enumerate()
        .map(|(i, (a, p))| (a, 1000.0 * p - i as f64))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .and_then(|(action, _)| match action {
            SearchMove::Physical(a) if a.kind >= 2 => game.resolve_hint(a),
            SearchMove::Physical(a) => Some(a),
            SearchMove::UnspecifiedClue => game.search_stall(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::simulation;
    use crate::model::Observation;

    #[test]
    fn no_trash_arrangements_retain_physical_and_representative_votes() {
        let arrangement = |rank, weight| Arrangement {
            deck: vec![Identity {
                suit_index: 0,
                rank,
            }],
            remaining: vec![],
            weight,
        };
        let groups = vec![
            Group {
                trash_mask: 0,
                property_index: None,
                weight: 6,
                arrangements: vec![
                    arrangement(1, 1),
                    arrangement(2, 1),
                    arrangement(3, 1),
                    arrangement(4, 3),
                ],
            },
            Group {
                trash_mask: 2,
                property_index: Some(0),
                weight: 2,
                arrangements: vec![arrangement(5, 2)],
            },
        ];
        let selected = representatives(groups);
        assert_eq!(
            selected
                .iter()
                .map(|(a, _)| a.deck[0].rank)
                .collect::<Vec<_>>(),
            [1, 2, 3, 4, 5, 1, 2, 3]
        );
        assert_eq!(
            selected.iter().map(|(_, p)| *p).collect::<Vec<_>>(),
            [
                0.125,
                0.125,
                0.125,
                0.375,
                0.25,
                1.0 / 3.0,
                1.0 / 3.0,
                1.0 / 3.0
            ]
        );
        assert_eq!(property_index(0b101, 3), None);
        assert_eq!(property_index(0b011, 3), Some(12));
    }

    #[test]
    fn search_offers_conventional_clues_in_order_and_unspecified_clue_after_discards() {
        let mut opening = Observation {
            starting_seat: 0,
            variant: crate::model::Variant::Base,
            level: 1,
            seat: 0,
            player_count: 2,
            hand_size: 5,
            events: vec![],
        };
        for o in 0..10 {
            opening.events.push(Event::Draw {
                order: o,
                player_index: o / 5,
                suit_index: if o < 5 { -1 } else { (o - 5) as i8 },
                rank: if o < 5 {
                    -1
                } else if o == 9 {
                    5
                } else {
                    1
                },
            });
        }
        let game = Game::replay(&opening).unwrap();
        let deal = simulation::sample(&opening, 1310).unwrap();
        let search = Search {
            goal: 25,
            optimistic: Default::default(),
            evaluated: Default::default(),
            start: Instant::now(),
            budget: Duration::from_secs(5),
        };
        let candidates = clues::candidates(&game);
        let hints = clues::all_actions(&candidates);
        assert!(hints.len() > 1);
        let choices = search.moves(&game, &deal, &hints);
        assert_eq!(
            choices,
            hints
                .into_iter()
                .map(SearchMove::Physical)
                .collect::<Vec<_>>()
        );

        let obs: Observation =
            serde_json::from_str(include_str!("../../oracle/fixtures/last-winning-play.json"))
                .unwrap();
        let game = Game::replay(&obs).unwrap();
        let deck = simulation::sample(&obs, 24).unwrap();
        let choices = search.moves(&game, &deck, &[]);
        assert!(choices
            .iter()
            .any(|a| matches!(a, SearchMove::Physical(action) if action.kind == 1)));
        assert_eq!(choices.last(), Some(&SearchMove::UnspecifiedClue));
        let fallback = SearchMove::UnspecifiedClue.choice(&game.state).unwrap();
        assert_eq!(
            (fallback.kind, fallback.target),
            (3, game.state.next_player(game.state.seat))
        );
    }

    #[test]
    fn green_four_wins_all_three_arrangements_without_revealing_the_observers_hand() {
        // Snapshot 60 of the public two-seat base H5 game with seed 1200.
        let observation: Observation = serde_json::from_str(include_str!(
            "../../oracle/fixtures/three-arrangement-endgame.json"
        ))
        .unwrap();
        let deal_a = simulation::sample(&observation, 0).unwrap();
        let deal_b = simulation::sample(&observation, 1).unwrap();
        let before = State::replay(&observation).unwrap();
        let hand = &before.hands[before.seat];
        assert!(hand.iter().any(|&o| deal_a[o] != deal_b[o]));
        assert_ne!(&deal_a[before.deck.len()..], &deal_b[before.deck.len()..]);
        for deal in [deal_a, deal_b] {
            let from_table = observation.for_seat(before.seat, &deal).unwrap();
            assert_eq!(from_table.events, observation.events);
            let game = Game::replay(&from_table).unwrap();
            let private_before = game.state.clone();
            let mut projected = game.state.clone();
            for &order in hand {
                projected.assign_for_search(order, deal[order]).unwrap();
                assert_eq!(projected.deck[order].identity, Some(deal[order]));
                for view in &game.players {
                    assert_eq!(
                        view.identity(&projected, order, true, false),
                        view.identity(&game.state, order, true, false),
                        "assigning order {order} changed player {:?}'s note",
                        view.seat
                    );
                }
            }
            let candidates = clues::candidates(&game);
            assert_eq!(solve(&game, 10_000, &candidates), Some(Action::play(45)));
            assert_eq!(game.state, private_before);
            assert!(hand.iter().all(|&o| game.state.deck[o].identity.is_none()));
        }
    }

    #[test]
    fn hidden_yellow_five_does_not_make_another_seats_slot_discardable() {
        // Base, five players, seed 1600, H8 turn 43. One of the 42
        // weighted arrangements has y5 in slot one of the observer's hand.
        let observation: Observation = serde_json::from_str(include_str!(
            "../../oracle/fixtures/positional-search-branch.json"
        ))
        .unwrap();
        let mut game = Game::replay(&observation).unwrap();
        let face = |suit_index, rank| Identity { suit_index, rank };
        let hand = game.state.hands[observation.seat].clone();
        assert_eq!(hand, [37, 33, 26, 24]);
        for (order, id) in hand
            .into_iter()
            .zip([face(1, 5), face(0, 2), face(2, 3), face(2, 1)])
        {
            game.state.assign_for_search(order, id).unwrap();
        }
        let mut deck: Vec<_> = game
            .state
            .deck
            .iter()
            .map(|card| card.identity.unwrap())
            .collect();
        game.rewind_enabled = false;
        let rank = |value| Action::clue(1, crate::model::Clue { kind: 1, value });
        game = advance(&game, rank(5), &deck).unwrap();
        deck.push(face(2, 3));
        game = advance(&game, Action::play(34), &deck).unwrap();
        game = advance(&game, rank(4), &deck).unwrap();
        deck.push(face(4, 1));
        game = advance(&game, Action::play(46), &deck).unwrap();

        let state = &game.state;
        let actor = state.current_player;
        assert_eq!(actor, 2);
        assert_eq!(state.endgame_turns, Some(5));
        assert_eq!(state.deck[37].identity, Some(face(1, 5)));
        assert_ne!(
            game.players[actor].identity(state, 37, true, false),
            Some(face(1, 5))
        );
        // If that private face is given to player 2's pre-existing notes,
        // they treat 47 as confirmed trash and make a positional discard.
        assert_eq!(
            super::super::signals::positional_for(&game, actor, 32),
            None
        );
        let search = Search {
            start: Instant::now(),
            budget: Duration::from_secs(5),
            goal: state.max_score(),
            optimistic: Default::default(),
            evaluated: Default::default(),
        };
        let actions = search.moves(&game, &deck, &[]);
        assert!(actions.contains(&SearchMove::Physical(Action::discard(32))));
        assert!(!actions.contains(&SearchMove::Physical(Action::discard(47))));
    }

    #[test]
    fn final_five_after_last_draw_and_clue() {
        let obs: Observation =
            serde_json::from_str(include_str!("../../oracle/fixtures/last-winning-play.json"))
                .unwrap();
        let game = Game::replay(&obs).unwrap();
        assert_eq!(
            (game.state.score(), game.state.endgame_turns),
            (24, Some(1))
        );
        assert_eq!(solve(&game, 0, &[]), Some(Action::play(49)));
        assert_eq!(solve(&game, 5000, &[]), Some(Action::play(49)));
        let deck = simulation::sample(&obs, 24).unwrap();
        assert_eq!(
            simulation::simulate(&obs, &deck, Some(Action::play(49))).unwrap(),
            25
        );
        assert_eq!(
            simulation::simulate(&obs, &deck, Some(Action::discard(49))).unwrap(),
            24
        );
    }
}

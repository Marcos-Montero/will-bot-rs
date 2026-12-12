//! Bounded search for the maximum still attainable score. Mirrors the arrangement,
//! weighted draw and convention-action phases of Will-Bot's shared/endgame.js.
use super::{
    beliefs::Game,
    clues::{self, Candidate},
    simulation,
};
use crate::model::{Action, Event, Identity, IdentitySet, Observation, State};
use web_time::{Duration, Instant};

type Pool = Vec<(Identity, u8)>;
#[derive(Clone)]
struct Arrangement {
    weight: u64,
    deck: Vec<Identity>,
    remaining: Pool,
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

struct Search {
    start: Instant,
    budget: Duration,
    goal: u8,
}

impl Search {
    fn time(&self) -> Option<()> {
        (self.start.elapsed() < self.budget).then_some(())
    }

    /// Condition on all exact identities; a conflicting convention inference is
    /// released as a group when the available copies cannot support all of it.
    fn arrange(&self, game: &Game) -> Option<Vec<Group>> {
        let s = &game.state;
        let mut deck: Vec<_> = s.deck.iter().map(|card| card.identity).collect();
        let hand = &s.hands[s.seat];
        let me = &game.players[s.seat];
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
            if known + orders.len() <= usize::from(id.copies()) {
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
            let missing = usize::from(id.copies()).checked_sub(known)?;
            if missing > 0 {
                pool.push((id, missing as u8));
            }
        }
        if pool
            .iter()
            .filter(|&&(id, n)| n == id.copies() && !s.is_basic_trash(id))
            .count()
            > 2
        {
            return None;
        }
        let mut groups = Vec::new();
        if pool.iter().map(|(_, n)| usize::from(*n)).sum::<usize>() != s.cards_left + slots.len() {
            return None;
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
        Some(groups)
    }

    #[allow(clippy::too_many_arguments)]
    fn arrange_slot(
        &self,
        game: &Game,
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
            if n == 0 || !game.thoughts[order].possible.contains(id) {
                continue;
            }
            deck[order] = Some(id);
            pool[i].1 -= 1;
            self.arrange_slot(
                game,
                rest,
                deck,
                pool,
                (trash << 1) | u8::from(game.state.is_basic_trash(id)),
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
                if usize::from(id.copies() - s.base_count(id))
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

    fn trivial(&self, games: &[Game], deck: &[Identity]) -> Option<Action> {
        let s = &games[0].state;
        let turns = s.endgame_turns?;
        if usize::from(self.goal - s.score()) > turns {
            return None;
        }
        let mut stacks = s.stacks.clone();
        let mut first = None;
        for offset in 0..turns {
            let seat = (s.current_player + offset) % s.player_count();
            let g = &games[seat];
            let mut possible = s.hands[seat].iter().copied().filter(|&o| g.playable(o));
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

    fn moves(&self, game: &Game, deck: &[Identity], clues: &[Candidate]) -> Vec<SearchMove> {
        let s = &game.state;
        let hand = &s.hands[s.seat];
        let mut moves: Vec<_> = hand
            .iter()
            .copied()
            .filter(|&o| game.playable(o))
            .map(Action::play)
            .collect();
        let stalled = s
            .history
            .iter()
            .rev()
            .take_while(|e| !matches!(e, Event::Play { .. } | Event::Discard { .. }))
            .filter(|e| matches!(e, Event::Clue { .. }))
            .count();
        let can_clue = s.clue_tokens > 0 && stalled <= s.player_count();
        let hints = if can_clue {
            clues::all_actions(clues)
        } else {
            Vec::new()
        };
        let pass = can_clue && hints.is_empty();
        moves.extend(hints);
        if s.pace() > 0 {
            let expected = hand
                .iter()
                .copied()
                .find(|&o| {
                    game.trash(o)
                        && (game.common.thoughts[o].touched(s.deck[o].clued)
                            || game.common.thoughts[o].chop_moved)
                })
                .or_else(|| game.chop(s.seat));
            let discard =
                super::signals::positional(game, expected.unwrap_or(usize::MAX)).or_else(|| {
                    let selected = expected
                        .filter(|&o| o != 0)
                        .or_else(|| hand.iter().copied().find(|&o| s.is_basic_trash(deck[o])));
                    selected.map(Action::discard)
                });
            if let Some(action) = discard.filter(|a| a.kind == 0 || s.clue_tokens < 8) {
                if !moves.contains(&action) {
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

    fn value(&self, games: &[Game], deck: &mut Vec<Identity>, pool: &mut Pool) -> Option<f64> {
        self.time()?;
        let s = &games[0].state;
        if s.score() == self.goal {
            return Some(1.0);
        }
        if self.trivial(games, deck).is_some() {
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
        let game = &games[s.current_player];
        let clue_options = clues::candidates(game);
        let mut best: f64 = 0.0;
        for action in self.moves(game, deck, &clue_options) {
            best = best.max(self.after(games, deck, pool, action)?);
            if best >= 1.0 {
                break;
            }
        }
        Some(best)
    }

    fn after(
        &self,
        games: &[Game],
        deck: &mut Vec<Identity>,
        pool: &mut Pool,
        action: SearchMove,
    ) -> Option<f64> {
        self.time()?;
        let SearchMove::Physical(action) = action else {
            // endgame.js advances the turn without creating any clue or
            // modifying a belief when no convention clue was available.
            let mut next = games.to_vec();
            for game in &mut next {
                let state = &mut game.state;
                state.clue_tokens -= 1;
                state.turn += 1;
                state.current_player = state.next_player(state.current_player);
                if let Some(turns) = &mut state.endgame_turns {
                    *turns -= 1;
                }
            }
            return self.value(&next, deck, pool);
        };
        if action.kind >= 2 || games[0].state.cards_left == 0 {
            let mut next = games.to_vec();
            simulation::advance(&mut next, action, deck).ok()?;
            return self.value(&next, deck, pool);
        }
        let total: f64 = pool.iter().map(|(_, n)| f64::from(*n)).sum();
        if total == 0.0 {
            return None;
        }
        let mut expected = 0.0;
        for i in 0..pool.len() {
            let (id, n) = pool[i];
            if n == 0 {
                continue;
            }
            deck.push(id);
            pool[i].1 -= 1;
            let mut next = games.to_vec();
            simulation::advance(&mut next, action, deck).ok()?;
            expected += self.value(&next, deck, pool)? * f64::from(n) / total;
            pool[i].1 += 1;
            deck.pop();
        }
        Some(expected.min(1.0))
    }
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
    let state = &game.state;
    let goal = state.max_score();
    let needed = usize::from(goal - state.score());
    if budget_ms == 0
        || needed == 0
        || !state.in_endgame()
        || needed > state.variant.suits() + 1
        || state.pace() < 0
        || state.endgame_turns.is_some_and(|n| n < needed)
    {
        return None;
    }
    let search = Search {
        start: Instant::now(),
        budget: Duration::from_millis(budget_ms),
        goal,
    };
    let groups = search.arrange(game)?;

    let obs = Observation {
        variant: state.variant,
        level: game.level,
        player_count: state.player_count(),
        hand_size: state.hand_size,
        seat: state.seat,
        events: state.history.clone(),
    };
    let mut votes: Vec<(SearchMove, f64)> = Vec::new();
    for (mut arrangement, weight) in representatives(groups) {
        search.time()?;
        if search.exhausted(state, &arrangement.deck) {
            continue;
        }
        let mut games = Vec::with_capacity(state.player_count());
        for seat in 0..state.player_count() {
            search.time()?;
            games.push(if seat == state.seat {
                game.clone()
            } else {
                Game::replay(&obs.for_seat(seat, &arrangement.deck).ok()?).ok()?
            });
        }
        for simulated in &mut games {
            simulated.rewind_enabled = false;
        }
        let mut best_moves = Vec::new();
        let mut best: f64 = 0.0;
        for action in search.moves(game, &arrangement.deck, candidates) {
            let rate = search.after(
                &games,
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
        .and_then(|(action, _)| action.choice(state))
}

#[cfg(test)]
mod tests {
    use super::*;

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
            start: Instant::now(),
            budget: Duration::from_secs(5),
        };
        let candidates = clues::candidates(&game);
        let hints = clues::all_actions(&candidates);
        assert!(hints.len() > 1);
        let choices = search.moves(&game, &deal, &candidates);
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
    fn final_five_after_last_draw_and_clue() {
        let obs: Observation =
            serde_json::from_str(include_str!("../../oracle/fixtures/last-winning-play.json"))
                .unwrap();
        let game = Game::replay(&obs).unwrap();
        assert_eq!(
            (game.state.score(), game.state.endgame_turns),
            (24, Some(1))
        );
        assert_eq!(solve(&game, 0, &[]), None);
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

// Independent Rust port of Finesse's Will-Bot forecast. SPDX-License-Identifier: GPL-3.0-only
use super::{beliefs::Game, select_budget};
use crate::model::{Action, Event, Identity, IdentitySet, Observation, State};

/// Count assignments of physical copies to distinct hidden slots. Each row
/// corresponds to the remaining pool suffix, each mask to unfilled slots.
/// The largest entry is bounded by 60P6, so all weights are exact integers.
pub struct Sampler {
    known: Vec<Option<Identity>>,
    hidden: Vec<usize>,
    pool: Vec<Identity>,
    allowed: Vec<usize>,
    ways: Vec<[u64; 64]>,
}

impl Sampler {
    pub fn new(obs: &Observation) -> Result<Self, String> {
        let state = State::replay(obs)?;
        let mut pool = Vec::new();
        for id in IdentitySet::all(obs.variant).iter() {
            pool.extend(std::iter::repeat_n(id, usize::from(obs.variant.copies(id) - state.opening_count(id))));
        }
        let known = state.deck.iter().map(|card| card.identity).collect();
        Self::from_constraints(pool, known, obs.hand_size, |order, id| {
            state.deck[order].possible.contains(id)
        })
    }

    pub(super) fn from_constraints(
        mut pool: Vec<Identity>,
        known: Vec<Option<Identity>>,
        hand_size: usize,
        allows: impl Fn(usize, Identity) -> bool,
    ) -> Result<Self, String> {
        let mut hidden = Vec::new();
        for (order, maybe_id) in known.iter().enumerate() {
            if let Some(id) = maybe_id {
                let index = pool
                    .iter()
                    .position(|copy| copy == id)
                    .ok_or("observed copies exceed deck")?;
                pool.remove(index);
            } else {
                hidden.push(order);
            }
        }
        if hidden.len() > hand_size || hidden.len() > 6 {
            return Err("unrevealed orders exceed the maximum hand size".into());
        }
        let full = (1 << hidden.len()) - 1;
        let allowed: Vec<_> = pool
            .iter()
            .map(|&id| {
                hidden.iter().enumerate().fold(0, |mask, (slot, &order)| {
                    mask | (usize::from(allows(order, id)) << slot)
                })
            })
            .collect();
        let mut ways = vec![[0u64; 64]; pool.len() + 1];
        ways[pool.len()][0] = 1;
        for i in (0..pool.len()).rev() {
            for mask in 0..=full {
                let mut count = ways[i + 1][mask];
                let mut slots = mask & allowed[i];
                while slots != 0 {
                    let bit = slots & slots.wrapping_neg();
                    count += ways[i + 1][mask ^ bit];
                    slots ^= bit;
                }
                ways[i][mask] = count;
            }
        }
        if ways[0][full] == 0 {
            return Err("no deals match the observation".into());
        }
        Ok(Self {
            known,
            hidden,
            pool,
            allowed,
            ways,
        })
    }

    pub fn deal(&self, seed: u64) -> Vec<Identity> {
        let mut rng = SplitMix64(seed);
        let mut dealt = self.known.clone();
        let mut future = Vec::new();
        let mut mask = (1 << self.hidden.len()) - 1;
        for (i, &id) in self.pool.iter().enumerate() {
            let next = &self.ways[i + 1];
            let mut choice = rng.below(self.ways[i][mask]);
            if choice < next[mask] {
                future.push(id);
                continue;
            }
            choice -= next[mask];
            let mut slots = mask & self.allowed[i];
            while slots != 0 {
                let bit = slots & slots.wrapping_neg();
                let weight = next[mask ^ bit];
                if choice < weight {
                    dealt[self.hidden[bit.trailing_zeros() as usize]] = Some(id);
                    mask ^= bit;
                    break;
                }
                choice -= weight;
                slots ^= bit;
            }
        }
        for i in (1..future.len()).rev() {
            future.swap(i, rng.below((i + 1) as u64) as usize);
        }
        dealt
            .into_iter()
            .map(|id| id.expect("positive assignment weight fills all slots"))
            .chain(future)
            .collect()
    }
}

struct SplitMix64(u64);
impl SplitMix64 {
    fn below(&mut self, bound: u64) -> u64 {
        let threshold = bound.wrapping_neg() % bound;
        loop {
            self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
            let mut value = self.0;
            value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
            value ^= value >> 31;
            if value >= threshold {
                return value % bound;
            }
        }
    }
}

pub fn sample(obs: &Observation, seed: u64) -> Result<Vec<Identity>, String> {
    Ok(Sampler::new(obs)?.deal(seed))
}

fn check_deal(state: &State, deck: &[Identity]) -> Result<(), String> {
    if deck.len() != state.variant.deck_size() - crate::model::IdentitySet::all(state.variant).iter().map(|id| usize::from(state.opening_count(id))).sum::<usize>() {
        return Err("wrong sampled deck size".into());
    }
    let mut counts = [[0u8; 5]; 6];
    for (order, &id) in deck.iter().enumerate() {
        if !IdentitySet::all(state.variant).contains(id) {
            return Err("invalid sampled identity".into());
        }
        let seen = &mut counts[id.suit_index as usize][id.rank as usize - 1];
        *seen += 1;
        if *seen > state.variant.copies(id) - state.opening_count(id) {
            return Err("too many copies in sampled deck".into());
        }
        if let Some(card) = state.deck.get(order) {
            if card.identity.is_some_and(|known| known != id) || !card.possible.contains(id) {
                return Err("sample contradicts observation".into());
            }
        }
    }
    Ok(())
}

/// The private deck lives in the referee. Only the public reveal/touch list
/// and the next redacted draw enter a seat's interpreter.
fn restore(obs: &Observation, deck: &[Identity]) -> Result<Vec<Game>, String> {
    check_deal(&State::replay(obs)?, deck)?;
    (0..obs.player_count)
        .map(|seat| Game::replay(&obs.for_seat(seat, deck)?))
        .collect()
}

fn resolve(state: &State, action: Action, deck: &[Identity]) -> Result<Event, String> {
    if !state.legal_actions().contains(&action) {
        return Err("illegal simulated action".into());
    }
    let actor = state.current_player;
    if let Some(clue) = action.as_clue() {
        let mut list = state.touched(action.target, clue);
        list.sort_unstable();
        return Ok(Event::Clue {
            giver: actor,
            target: action.target,
            clue,
            list,
        });
    }
    let order = action.target;
    let id = deck[order];
    let Identity { suit_index, rank } = id;
    if action.kind == 0 && state.is_playable(id) {
        Ok(Event::Play {
            player_index: actor,
            order,
            suit_index,
            rank,
        })
    } else {
        Ok(Event::Discard {
            player_index: actor,
            order,
            suit_index,
            rank,
            failed: action.kind == 0,
        })
    }
}

pub fn simulate(obs: &Observation, deck: &[Identity], first: Option<Action>) -> Result<u8, String> {
    simulate_with_budget(obs, deck, first, 100)
}

pub fn simulate_with_budget(
    obs: &Observation,
    deck: &[Identity],
    first: Option<Action>,
    budget_ms: u64,
) -> Result<u8, String> {
    let mut games = restore(obs, deck)?;
    let mut forced = first;
    loop {
        let state = &games[0].state;
        if state.ended() || state.score() == state.max_score() {
            return Ok(state.score());
        }
        let actor = state.current_player;
        let move_ = match forced.take() {
            Some(action) => action,
            None => select_budget(&games[actor], budget_ms)?.action,
        };
        advance(&mut games, move_, deck)?;
    }
}

trait ReplaySeat {
    fn state(&self) -> &State;
    fn apply_event(&mut self, event: &Event) -> Result<(), String>;
}

impl ReplaySeat for Game {
    fn state(&self) -> &State { &self.state }
    fn apply_event(&mut self, event: &Event) -> Result<(), String> { self.apply(event) }
}

impl ReplaySeat for State {
    fn state(&self) -> &State { self }
    fn apply_event(&mut self, event: &Event) -> Result<(), String> { self.apply(event) }
}

pub(super) fn simulate_policy(
    obs: &Observation,
    deck: &[Identity],
    mut first: Option<Action>,
    mut decide: impl FnMut(&Observation) -> Result<Action, String>,
) -> Result<u8, String> {
    check_deal(&State::replay(obs)?, deck)?;
    let mut seats = (0..obs.player_count)
        .map(|seat| State::replay(&obs.for_seat(seat, deck)?))
        .collect::<Result<Vec<_>, String>>()?;
    loop {
        let state = &seats[seats[0].current_player];
        if state.ended() || state.score() == state.max_score() {
            return Ok(state.score());
        }
        let action = match first.take() {
            Some(action) => action,
            None => decide(&Observation {
                seat: state.seat,
                events: state.history.clone(),
                ..obs.clone()
            })?,
        };
        advance_seats(&mut seats, action, deck)?;
    }
}

pub(super) fn advance(games: &mut [Game], action: Action, deck: &[Identity]) -> Result<(), String> {
    advance_seats(games, action, deck)
}

fn advance_seats<T: ReplaySeat>(games: &mut [T], action: Action, deck: &[Identity]) -> Result<(), String> {
    let state = games[0].state();
    let actor = state.current_player;
    let num = state.turn;
    let current_player_index = state.next_player(actor);
    let next_order = state.deck.len();
    let event = resolve(games[actor].state(), action, deck)?;
    for game in games.iter_mut() {
        game.apply_event(&event)?;
    }
    let state = games[0].state();
    if state.ended() || state.score() == state.max_score() {
        return Ok(());
    }
    for (seat, game) in games.iter_mut().enumerate() {
        if !matches!(event, Event::Clue { .. }) && game.state().cards_left > 0 {
            let id = *deck.get(next_order).ok_or("missing simulated draw")?;
            let (suit_index, rank) = if seat == actor {
                (-1, -1)
            } else {
                (id.suit_index as i8, id.rank as i8)
            };
            game.apply_event(&Event::Draw {
                player_index: actor,
                order: next_order,
                suit_index,
                rank,
            })?;
        }
        game.apply_event(&Event::Turn {
            num,
            current_player_index,
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_rollouts_hide_own_cards_and_undrawn_replacements_at_every_turn() {
        for (variant, player_count, hand_size, starting_seat) in [
            (crate::model::Variant::Base, 2, 5, 0),
            (crate::model::Variant::Base, 2, 5, 1),
            (crate::model::Variant::Rainbow, 5, 4, 0),
        ] {
            let mut opening = Observation {
                opening: None,
                starting_seat,
                variant,
                level: 1,
                seat: 0,
                player_count,
                hand_size,
                events: vec![],
            };
            let deck = sample(&opening, 1310).unwrap();
            let start = player_count * hand_size;
            for (order, &id) in deck[..start].iter().enumerate() {
                let owner = order / hand_size;
                opening.events.push(Event::Draw {
                    player_index: owner,
                    order,
                    suit_index: if owner == 0 { -1 } else { id.suit_index as i8 },
                    rank: if owner == 0 { -1 } else { id.rank as i8 },
                });
            }
            let mut games = restore(&opening, &deck).unwrap();
            assert!(games.iter().all(|game| game.state.current_player == starting_seat));
            let mut tested_first = vec![false; player_count];
            let mut replacements = vec![0; player_count];
            loop {
                let drawn = games[0].state.deck.len();
                for (seat, game) in games.iter().enumerate() {
                    let s = &game.state;
                    assert_eq!(s.deck.len(), drawn);
                    assert_eq!(drawn + s.cards_left, deck.len());
                    assert!(s
                        .history
                        .iter()
                        .all(|e| !matches!(e,Event::Draw{order,..} if *order>=drawn)));
                    for (owner, hand) in s.hands.iter().enumerate() {
                        for &order in hand {
                            assert_eq!(
                                s.deck[order].identity,
                                (owner != seat).then(|| deck[order])
                            );
                        }
                    }
                    for e in &s.history {
                        if let Event::Draw {
                            player_index,
                            order,
                            suit_index,
                            rank,
                        } = *e
                        {
                            let expected = if seat == player_index {
                                (-1, -1)
                            } else {
                                let id = deck[order];
                                (id.suit_index as i8, id.rank as i8)
                            };
                            assert_eq!((suit_index, rank), expected);
                        }
                    }
                }
                let s = &games[0].state;
                if s.ended() || s.score() == s.max_score() {
                    break;
                }
                let actor = s.current_player;
                let decision = select_budget(&games[actor], 0).unwrap();
                if !tested_first[actor] {
                    let seat = &games[actor].state;
                    let prefix = Observation {
                        seat: actor,
                        events: seat.history.clone(),
                        ..opening.clone()
                    };
                    let (order, other) = seat.hands[actor]
                        .iter()
                        .find_map(|&order| {
                            (drawn..deck.len())
                                .find(|&n| {
                                    deck[n] != deck[order]
                                        && seat.deck[order].possible.contains(deck[n])
                                })
                                .map(|n| (order, n))
                        })
                        .unwrap();
                    let mut different = deck.clone();
                    different.swap(order, other);
                    different[drawn..].reverse();
                    let alternate = restore(&prefix, &different).unwrap();
                    assert_eq!(alternate[actor].state.history, seat.history);
                    assert_eq!(alternate[actor].thoughts, games[actor].thoughts);
                    let other_decision = select_budget(&alternate[actor], 0).unwrap();
                    assert_eq!(
                        (other_decision.action, other_decision.reason),
                        (decision.action, decision.reason)
                    );
                    tested_first[actor] = true;
                }
                advance(&mut games, decision.action, &deck).unwrap();
                if games[0].state.deck.len() > drawn {
                    replacements[actor] += 1;
                }
            }
            assert!(tested_first.into_iter().all(|tested| tested));
            assert!(replacements.into_iter().all(|draws| draws > 0));
        }
    }

    #[test]
    fn sampled_public_regression_deals_respect_all_evidence() {
        let obs: Observation =
            serde_json::from_str(include_str!("../../oracle/fixtures/blue-four.json")).unwrap();
        let sampler = Sampler::new(&obs).unwrap();
        for seed in 0..16 {
            let deck = sampler.deal(seed);
            let games = restore(&obs, &deck).unwrap();
            for (seat, g) in games.iter().enumerate() {
                assert_eq!(g.state.deck.len() + g.state.cards_left, deck.len());
                for &o in &g.state.hands[seat] {
                    assert!(g.state.deck[o].identity.is_none());
                }
            }
        }
        let deck = sampler.deal(143);
        assert_eq!(deck, sample(&obs, 143).unwrap());
        let mut bad_deck = deck.clone();
        bad_deck[0] = Identity {
            suit_index: 9,
            rank: 5,
        };
        assert!(simulate(&obs, &bad_deck, None).is_err());
        assert!(simulate(&obs, &deck, Some(Action::discard(500))).is_err());
        let score = simulate(&obs, &deck, None).unwrap();
        assert!(score <= 25);
    }
}

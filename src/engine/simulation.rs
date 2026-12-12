// Independent Rust port of Finesse's Will-Bot forecast. SPDX-License-Identifier: GPL-3.0-only
use super::{beliefs::Game, select_budget};
use crate::model::{Action, Event, Identity, IdentitySet, Observation, State};

/// Count assignments of physical copies to distinct hidden slots. Each row
/// corresponds to the remaining pool suffix, each mask to unfilled slots.
/// The largest entry is bounded by 60P5, so all weights are exact integers.
pub struct Sampler {
    known: Vec<Option<Identity>>,
    hidden: Vec<usize>,
    pool: Vec<Identity>,
    allowed: Vec<usize>,
    ways: Vec<[u64; 32]>,
}

impl Sampler {
    pub fn new(obs: &Observation) -> Result<Self, String> {
        let state = State::replay(obs)?;
        let mut pool = Vec::new();
        for id in IdentitySet::all(obs.variant).iter() {
            pool.extend(std::iter::repeat_n(id, usize::from(id.copies())));
        }
        let known: Vec<_> = state.deck.iter().map(|card| card.identity).collect();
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
        let full = (1 << hidden.len()) - 1;
        let allowed: Vec<_> = pool
            .iter()
            .map(|&id| {
                hidden.iter().enumerate().fold(0, |mask, (slot, &order)| {
                    mask | (usize::from(state.deck[order].possible.contains(id)) << slot)
                })
            })
            .collect();
        let mut ways = vec![[0u64; 32]; pool.len() + 1];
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
    if deck.len() != state.variant.deck_size() {
        return Err("wrong sampled deck size".into());
    }
    let mut counts = [[0u8; 5]; 6];
    for (order, &id) in deck.iter().enumerate() {
        if !IdentitySet::all(state.variant).contains(id) {
            return Err("invalid sampled identity".into());
        }
        let seen = &mut counts[id.suit_index as usize][id.rank as usize - 1];
        *seen += 1;
        if *seen > id.copies() {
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
            None => select_budget(&games[actor], 100)?.action,
        };
        advance(&mut games, move_, deck)?;
    }
}

pub(super) fn advance(games: &mut [Game], action: Action, deck: &[Identity]) -> Result<(), String> {
    let state = &games[0].state;
    let actor = state.current_player;
    let num = state.turn;
    let current_player_index = state.next_player(actor);
    let next_order = state.deck.len();
    let event = resolve(&games[actor].state, action, deck)?;
    for game in games.iter_mut() {
        game.apply(&event)?;
    }
    let state = &games[0].state;
    if state.ended() || state.score() == state.max_score() {
        return Ok(());
    }
    for (seat, game) in games.iter_mut().enumerate() {
        if !matches!(event, Event::Clue { .. }) && game.state.cards_left > 0 {
            let id = *deck.get(next_order).ok_or("missing simulated draw")?;
            let (suit_index, rank) = if seat == actor {
                (-1, -1)
            } else {
                (id.suit_index as i8, id.rank as i8)
            };
            game.apply(&Event::Draw {
                player_index: actor,
                order: next_order,
                suit_index,
                rank,
            })?;
        }
        game.apply(&Event::Turn {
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

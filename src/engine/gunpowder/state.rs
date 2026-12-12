use super::{Observation, Sampler};
use crate::model::{Action, Clue, Event, Identity};
use serde::Deserialize;

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Layout {
    Gunpowder,
    RainbowGunpowder,
}

impl Layout {
    fn suits(self) -> usize {
        match self {
            Self::Gunpowder => 6,
            Self::RainbowGunpowder => 7,
        }
    }

    fn powder(self, suit: u8) -> bool {
        usize::from(suit) + 1 == self.suits()
    }

    pub(super) fn depth(self, id: Identity) -> u8 {
        if self.powder(id.suit_index) {
            6 - id.rank
        } else {
            id.rank
        }
    }

    pub(super) fn copies(self, id: Identity) -> u8 {
        Identity {
            rank: self.depth(id),
            ..id
        }
        .copies()
    }

    fn valid(self, id: Identity) -> bool {
        usize::from(id.suit_index) < self.suits() && (1..=5).contains(&id.rank)
    }

    pub(super) fn identities(self) -> impl Iterator<Item = Identity> {
        (0..self.suits() as u8)
            .flat_map(|suit_index| (1..=5).map(move |rank| Identity { suit_index, rank }))
    }

    fn all(self) -> u64 {
        (1 << (5 * self.suits())) - 1
    }

    pub(super) fn clue_mask(self, clue: Clue) -> u64 {
        self.identities()
            .filter(|id| match clue.kind {
                0 => {
                    id.suit_index == clue.value
                        || self == Self::RainbowGunpowder && id.suit_index == 5
                }
                1 => id.rank == clue.value,
                _ => false,
            })
            .fold(0, |mask, id| mask | bit(id))
    }
}

pub(super) fn index(id: Identity) -> usize {
    usize::from(id.suit_index) * 5 + usize::from(id.rank - 1)
}

pub(super) fn bit(id: Identity) -> u64 {
    1 << index(id)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Deal,
    Act,
    Replace,
    Advance,
}

struct Card {
    face: Option<Identity>,
    literal: u64,
}

pub(super) struct Board {
    pub(super) layout: Layout,
    pub(super) seat: usize,
    pub(super) actor: usize,
    pub(super) turn: usize,
    pub(super) hands: Vec<Vec<usize>>,
    pub(super) tokens: u8,
    cards: Vec<Card>,
    pub(super) seen: [u8; 35],
    pub(super) spent: [u8; 35],
    stacks: [u8; 7],
    discards: [u8; 35],
    strikes: u8,
    hand_size: usize,
    final_turns: Option<usize>,
    phase: Phase,
}

impl Board {
    pub(super) fn new(obs: &Observation, seat: usize) -> Result<Self, String> {
        let normal: usize = match obs.player_count {
            2 | 3 => 5,
            4 | 5 => 4,
            6 => 3,
            _ => return Err("invalid number of players".into()),
        };
        if seat >= obs.player_count
            || obs.starting_seat >= obs.player_count
            || obs.hand_size.abs_diff(normal) > 1
        {
            return Err("invalid seat or hand size".into());
        }
        Ok(Self {
            layout: obs.variant,
            seat,
            actor: obs.starting_seat,
            turn: 0,
            hand_size: obs.hand_size,
            hands: vec![Vec::new(); obs.player_count],
            tokens: 8,
            cards: Vec::new(),
            stacks: [0; 7],
            seen: [0; 35],
            spent: [0; 35],
            discards: [0; 35],
            strikes: 0,
            final_turns: None,
            phase: Phase::Deal,
        })
    }

    pub(super) fn replay(obs: &Observation) -> Result<Self, String> {
        let mut board = Self::new(obs, obs.seat)?;
        for (i, event) in obs.events.iter().enumerate() {
            board
                .apply(event)
                .map_err(|error| format!("event {i}: {error}"))?;
        }
        Ok(board)
    }

    pub(super) fn score(&self) -> u8 {
        self.stacks.iter().sum()
    }

    pub(super) fn ended(&self) -> bool {
        self.strikes == 3
            || self.final_turns == Some(0)
            || usize::from(self.score()) == self.layout.suits() * 5
    }

    pub(super) fn playable(&self, id: Identity) -> bool {
        self.layout.depth(id) == self.stacks[usize::from(id.suit_index)] + 1
    }

    pub(super) fn trash(&self, id: Identity) -> bool {
        let depth = self.layout.depth(id);
        let stack = self.stacks[usize::from(id.suit_index)];
        depth <= stack
            || (stack + 1..=depth).any(|d| {
                let rank = if self.layout.powder(id.suit_index) {
                    6 - d
                } else {
                    d
                };
                let needed = Identity { rank, ..id };
                self.discards[index(needed)] == self.layout.copies(needed)
            })
    }

    pub(super) fn active(&self) -> bool {
        self.phase == Phase::Act && self.actor == self.seat && !self.ended()
    }

    pub(super) fn face(&self, order: usize) -> Option<Identity> {
        self.cards[order].face
    }
    pub(super) fn literal(&self, order: usize) -> u64 {
        self.cards[order].literal
    }
    pub(super) fn orders(&self) -> usize {
        self.cards.len()
    }

    pub(super) fn touched(&self, target: usize, mask: u64) -> Vec<usize> {
        self.hands[target]
            .iter()
            .copied()
            .filter(|&o| self.face(o).is_some_and(|id| mask & bit(id) != 0))
            .collect()
    }

    fn register(&mut self, id: Identity) -> Result<(), String> {
        if !self.layout.valid(id) || self.seen[index(id)] >= self.layout.copies(id) {
            return Err("invalid identity or excess visible copies".into());
        }
        self.seen[index(id)] += 1;
        Ok(())
    }

    pub(super) fn apply(&mut self, event: &Event) -> Result<(), String> {
        match *event {
            Event::Draw {
                player_index,
                order,
                suit_index,
                rank,
            } => {
                let deal = self.phase == Phase::Deal;
                if order != self.cards.len()
                    || order >= self.layout.suits() * 10
                    || player_index >= self.hands.len()
                    || self.hands[player_index].len() >= self.hand_size
                    || !(deal || self.phase == Phase::Replace && self.actor == player_index)
                {
                    return Err("invalid draw order, player or phase".into());
                }
                let face = if self.seat == player_index {
                    if (suit_index, rank) != (-1, -1) {
                        return Err("observer's draw must be hidden".into());
                    }
                    None
                } else {
                    let id = Identity {
                        suit_index: suit_index as u8,
                        rank: rank as u8,
                    };
                    self.register(id)?;
                    Some(id)
                };
                self.cards.push(Card {
                    face,
                    literal: self.layout.all(),
                });
                self.hands[player_index].push(order);
                if self.cards.len() == self.layout.suits() * 10 {
                    self.final_turns = Some(self.hands.len());
                }
                if !deal {
                    self.phase = Phase::Advance;
                } else if self.cards.len() == self.hands.len() * self.hand_size {
                    self.phase = Phase::Act;
                    self.turn = 1;
                }
            }
            Event::Clue {
                giver,
                target,
                clue,
                ref list,
            } => {
                self.check_actor(giver)?;
                if target >= self.hands.len()
                    || target == giver
                    || self.tokens == 0
                    || !valid_clue(clue)
                    || list.is_empty()
                    || list
                        .iter()
                        .enumerate()
                        .any(|(i, o)| !self.hands[target].contains(o) || list[..i].contains(o))
                {
                    return Err("invalid clue or touched orders".into());
                }
                let mask = self.layout.clue_mask(clue);
                for &o in &self.hands[target] {
                    let evidence = if list.contains(&o) { mask } else { !mask };
                    let card = &mut self.cards[o];
                    if card.literal & evidence == 0
                        || card.face.is_some_and(|id| bit(id) & evidence == 0)
                    {
                        return Err("clue contradicts observed cards".into());
                    }
                    card.literal &= evidence;
                }
                self.tokens -= 1;
                self.finish_action(false);
            }
            Event::Play {
                player_index,
                order,
                suit_index,
                rank,
            }
            | Event::Discard {
                player_index,
                order,
                suit_index,
                rank,
                ..
            } => {
                self.check_actor(player_index)?;
                let position = self.hands[player_index]
                    .iter()
                    .position(|&o| o == order)
                    .ok_or("reveal outside hand")?;
                let id = Identity { suit_index, rank };
                if !self.layout.valid(id)
                    || self.literal(order) & bit(id) == 0
                    || self.face(order).is_some_and(|f| f != id)
                {
                    return Err("invalid revealed identity".into());
                }
                let success = matches!(event, Event::Play { .. });
                let failed = matches!(event, Event::Discard { failed: true, .. });
                if success && !self.playable(id)
                    || failed && self.playable(id)
                    || (!success && !failed && self.tokens == 8)
                {
                    return Err("reveal conflicts with stack or clue tokens".into());
                }
                if self.face(order).is_none() {
                    self.register(id)?;
                    self.cards[order].face = Some(id);
                }
                self.hands[player_index].remove(position);
                self.spent[index(id)] += 1;
                if success {
                    let stack = &mut self.stacks[usize::from(suit_index)];
                    *stack += 1;
                    if *stack == 5 {
                        self.tokens = (self.tokens + 1).min(8);
                    }
                } else {
                    self.discards[index(id)] += 1;
                    if failed {
                        self.strikes += 1;
                    } else {
                        self.tokens += 1;
                    }
                }
                self.finish_action(true);
            }
            Event::Turn {
                num,
                current_player_index,
            } => {
                if self.phase != Phase::Advance
                    || num != self.turn
                    || current_player_index != (self.actor + 1) % self.hands.len()
                {
                    return Err("inconsistent turn boundary".into());
                }
                self.actor = current_player_index;
                self.turn += 1;
                self.phase = Phase::Act;
            }
        }
        Ok(())
    }

    fn check_actor(&self, actor: usize) -> Result<(), String> {
        if self.phase != Phase::Act || actor != self.actor || self.ended() {
            return Err("action outside active turn".into());
        }
        Ok(())
    }

    fn finish_action(&mut self, replace: bool) {
        if let Some(turns) = &mut self.final_turns {
            *turns -= 1;
        }
        self.phase = if replace && self.cards.len() < self.layout.suits() * 10 {
            Phase::Replace
        } else {
            Phase::Advance
        };
    }

    pub(super) fn sampler(&self) -> Result<Sampler, String> {
        let pool = self
            .layout
            .identities()
            .flat_map(|id| std::iter::repeat_n(id, usize::from(self.layout.copies(id))))
            .collect();
        let known = self.cards.iter().map(|card| card.face).collect();
        Sampler::from_constraints(pool, known, self.hand_size, |o, id| {
            self.literal(o) & bit(id) != 0
        })
    }

    pub(super) fn validate_deck(&self, deck: &[Identity]) -> Result<(), String> {
        if deck.len() != self.layout.suits() * 10 {
            return Err("wrong sampled deck size".into());
        }
        let mut counts = [0; 35];
        for (o, &id) in deck.iter().enumerate() {
            if !self.layout.valid(id)
                || counts[index(id)] >= self.layout.copies(id)
                || self
                    .cards
                    .get(o)
                    .is_some_and(|c| c.face.is_some_and(|f| f != id) || c.literal & bit(id) == 0)
            {
                return Err("sampled deck contradicts the observation or copy counts".into());
            }
            counts[index(id)] += 1;
        }
        Ok(())
    }

    pub(super) fn resolve(&self, action: Action, deck: &[Identity]) -> Result<Event, String> {
        if !self.active() {
            return Err("no active turn for this seat".into());
        }
        if let Some(clue) = action.as_clue() {
            if !valid_clue(clue)
                || action.target >= self.hands.len()
                || action.target == self.actor
                || self.tokens == 0
            {
                return Err("illegal simulated clue".into());
            }
            let list = self.touched(action.target, self.layout.clue_mask(clue));
            if list.is_empty() {
                return Err("empty simulated clue".into());
            }
            return Ok(Event::Clue {
                giver: self.actor,
                target: action.target,
                clue,
                list,
            });
        }
        if action.kind > 1
            || action.value.is_some()
            || !self.hands[self.actor].contains(&action.target)
            || action.kind == 1 && self.tokens == 8
        {
            return Err("illegal simulated card action".into());
        }
        let Identity { suit_index, rank } = deck[action.target];
        if action.kind == 0 && self.playable(deck[action.target]) {
            Ok(Event::Play {
                player_index: self.actor,
                order: action.target,
                suit_index,
                rank,
            })
        } else {
            Ok(Event::Discard {
                player_index: self.actor,
                order: action.target,
                suit_index,
                rank,
                failed: action.kind == 0,
            })
        }
    }
}

fn valid_clue(clue: Clue) -> bool {
    match clue.kind {
        0 => clue.value < 5,
        1 => (1..=5).contains(&clue.value),
        _ => false,
    }
}

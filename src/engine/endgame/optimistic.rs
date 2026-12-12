//! Upper bound with all current hands revealed and every compatible order
//! of the remaining draws allowed. Mirrors endgame-helper.js's simpler search.
use super::{Pool, Search, SearchMove};
use crate::model::{Identity, IdentitySet, State, Variant};

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct World {
    variant: Variant,
    hands: Vec<Vec<Identity>>,
    stacks: Vec<u8>,
    max_ranks: Vec<u8>,
    discards: Vec<[u8; 5]>,
    remaining: Pool,
    seat: usize,
    clues: i16,
    turns: Option<usize>,
    strikes: u8,
}

impl World {
    pub fn from_state(s: &State, deck: &[Identity], remaining: &Pool) -> Self {
        Self {
            variant: s.variant,
            hands: s
                .hands
                .iter()
                .map(|hand| hand.iter().map(|&o| deck[o]).collect())
                .collect(),
            stacks: s.stacks.clone(),
            max_ranks: s.max_ranks.clone(),
            discards: s.discard_stacks.clone(),
            remaining: remaining.clone(),
            seat: s.current_player,
            clues: s.clue_tokens,
            turns: s.endgame_turns,
            strikes: s.strikes,
        }
    }

    fn trash(&self, face: Identity) -> bool {
        let suit = usize::from(face.suit_index);
        face.rank <= self.stacks[suit] || face.rank > self.max_ranks[suit]
    }

    fn missing(&self, face: Identity) -> u8 {
        self.variant.copies(face)
            - self.discards[usize::from(face.suit_index)][usize::from(face.rank - 1)]
    }

    fn possible(&self, search: &Search) -> Option<bool> {
        search.time()?;
        let score: u8 = self.stacks.iter().sum();
        if score == search.goal {
            return Some(true);
        }
        let left: usize = self.remaining.iter().map(|(_, n)| usize::from(*n)).sum();
        let gap = usize::from(search.goal - score);
        let capacity = left + self.hands.len();
        if self.strikes >= 3 || capacity < gap || self.turns.is_some_and(|t| t < gap) {
            return Some(false);
        }
        let void = self
            .hands
            .iter()
            .filter(|h| h.iter().all(|&id| self.trash(id)))
            .count();
        if void > capacity - gap {
            return Some(false);
        }
        let mut double = 0;
        if left <= 1 {
            for hand in &self.hands {
                let obliged: IdentitySet = hand
                    .iter()
                    .copied()
                    .filter(|&id| {
                        !self.trash(id)
                            && hand.iter().filter(|&&other| other == id).count()
                                == usize::from(self.missing(id))
                    })
                    .collect();
                if obliged.len() > 1 {
                    double += 1;
                }
            }
            if double > usize::from(left > 0) {
                return Some(false);
            }
        }
        if let Some(result) = search.optimistic.borrow().get(self) {
            return Some(*result);
        }
        let mut tried = IdentitySet(0);
        let mut choices = Vec::new();
        let hand = &self.hands[self.seat];
        for (i, &id) in hand.iter().enumerate() {
            if self.stacks[usize::from(id.suit_index)] + 1 == id.rank && !tried.contains(id) {
                tried = tried.union(IdentitySet::singleton(id));
                choices.push(Some((i, true)));
            }
        }
        if self.clues > 0 {
            choices.push(None);
        }
        if let Some(i) = hand.iter().position(|&id| self.trash(id)) {
            choices.push(Some((i, false)));
        }
        let mut won = false;
        'moves: for action in choices {
            if action.is_none() || left == 0 {
                if let Some(next) = self.after_local(action, None) {
                    if next.possible(search)? {
                        won = true;
                        break;
                    }
                }
            } else {
                for (i, &(_, n)) in self.remaining.iter().enumerate() {
                    if n == 0 {
                        continue;
                    }
                    if let Some(next) = self.after_local(action, Some(i)) {
                        if next.possible(search)? {
                            won = true;
                            break 'moves;
                        }
                    }
                }
            }
        }
        search.time()?;
        search.optimistic.borrow_mut().insert(self.clone(), won);
        Some(won)
    }

    fn after_local(&self, action: Option<(usize, bool)>, draw: Option<usize>) -> Option<Self> {
        let mut next = self.clone();
        let hand = &mut next.hands[self.seat];
        next.seat = (self.seat + 1) % self.hands.len();
        if let Some(t) = &mut next.turns {
            *t = t.checked_sub(1)?;
        }
        if let Some((i, play)) = action {
            let face = hand.remove(i);
            let suit = usize::from(face.suit_index);
            if play && next.stacks[suit] + 1 == face.rank {
                next.stacks[suit] += 1;
                if face.rank == 5 {
                    next.clues = (next.clues + 1).min(8);
                }
            } else {
                if face.rank > self.stacks[suit]
                    && face.rank <= self.max_ranks[suit]
                    && self.missing(face) == 1
                {
                    return None;
                }
                next.discards[suit][usize::from(face.rank - 1)] += 1;
                if play {
                    next.strikes += 1;
                } else {
                    next.clues = (next.clues + 1).min(8);
                }
            }
            if let Some(i) = draw {
                let (id, n) = &mut next.remaining[i];
                *n -= 1;
                hand.insert(0, *id);
                if next.remaining.iter().all(|(_, n)| *n == 0) {
                    next.turns = Some(next.hands.len());
                }
            }
        } else {
            next.clues -= 1;
        }
        Some(next)
    }

    pub fn after(
        &self,
        s: &State,
        action: SearchMove,
        draw: Option<usize>,
        search: &Search,
    ) -> Option<bool> {
        let played = match action {
            SearchMove::Physical(a) if a.kind < 2 => Some((
                s.hands[self.seat].iter().position(|&o| o == a.target)?,
                a.kind == 0,
            )),
            _ => None,
        };
        match self.after_local(played, draw) {
            Some(next) => next.possible(search),
            None => Some(false),
        }
    }
}

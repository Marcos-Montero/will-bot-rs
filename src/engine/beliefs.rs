// Ported from Will-Bot JS 1.12.0. SPDX-License-Identifier: GPL-3.0-only
use super::connections::Connections;
use crate::model::{Clue, Event, Identity, IdentitySet, Observation, State};

#[derive(Clone, Debug)]
pub struct Thought {
    pub possible: IdentitySet,
    pub inferred: IdentitySet,
    pub chop_moved: bool,
    pub finesse: Option<usize>,
    pub first_chop: bool,
}

#[derive(Clone)]
pub struct Game {
    pub state: State,
    pub thoughts: Vec<Thought>,
    pub level: u8,
    pub connections: Connections,
}

pub fn select(set: IdentitySet, f: impl Fn(Identity) -> bool) -> IdentitySet {
    set.iter()
        .filter(|&id| f(id))
        .fold(IdentitySet(0), |acc, id| {
            acc.union(IdentitySet::singleton(id))
        })
}

impl Game {
    pub fn replay(obs: &Observation) -> Result<Self, String> {
        let mut game = Game {
            state: State::new(obs)?,
            thoughts: Vec::new(),
            level: obs.level,
            connections: Connections::default(),
        };
        for event in &obs.events {
            game.apply(event)?;
        }
        Ok(game)
    }

    pub fn chop(&self, seat: usize) -> Option<usize> {
        self.state.hands[seat].iter().rev().copied().find(|&o| {
            !self.state.deck[o].clued
                && !self.thoughts[o].chop_moved
                && self.thoughts[o].finesse.is_none()
        })
    }

    pub fn focus(&self, target: usize, list: &[usize]) -> Option<usize> {
        self.chop(target)
            .filter(|o| list.contains(o))
            .or_else(|| {
                list.iter()
                    .copied()
                    .filter(|&o| !self.state.deck[o].clued)
                    .max()
            })
            .or_else(|| {
                list.iter()
                    .copied()
                    .filter(|&o| self.thoughts[o].chop_moved)
                    .max()
            })
            .or_else(|| list.iter().copied().max())
    }

    pub fn possibilities(&self, order: usize) -> IdentitySet {
        let t = &self.thoughts[order];
        if t.inferred.is_empty() {
            t.possible
        } else {
            t.inferred
        }
    }

    pub fn playable(&self, o: usize) -> bool {
        let poss = self.possibilities(o);
        !poss.is_empty() && poss.iter().all(|id| self.state.is_playable(id))
    }

    pub fn trash(&self, o: usize) -> bool {
        let poss = self.possibilities(o);
        !poss.is_empty() && poss.iter().all(|id| self.state.is_basic_trash(id))
    }

    pub fn apply(&mut self, event: &Event) -> Result<(), String> {
        // Focus is defined on the hand *before* this clue changes its chop.
        let focused = match event {
            Event::Clue { target, list, .. }
                if *target < self.state.hands.len()
                    && list.iter().all(|&o| o < self.thoughts.len()) =>
            {
                self.focus(*target, list)
                    .map(|o| (o, self.chop(*target) == Some(o), self.state.deck[o].clued))
            }
            _ => None,
        };
        self.state.apply(event)?;
        if let Event::Draw { order, .. } = event {
            let possible = self.state.deck[*order].possible;
            self.thoughts.push(Thought {
                possible,
                inferred: possible,
                chop_moved: false,
                finesse: None,
                first_chop: false,
            });
        }
        self.eliminate();
        if let (
            Event::Clue {
                giver,
                target,
                clue,
                list,
            },
            Some((o, chop, old)),
        ) = (event, focused)
        {
            self.interpret(*giver, *target, *clue, list, o, chop, old);
        }
        self.connections
            .update(&self.state, &mut self.thoughts, event, focused);
        Ok(())
    }

    fn eliminate(&mut self) {
        let state = &self.state;
        let mut possible: Vec<_> = state.deck.iter().map(|c| c.possible).collect();
        loop {
            let mut known = [0u8; 30];
            let mut hidden_from = [0u8; 30];
            for card in &state.deck {
                if let Some(id) = card.identity.or_else(|| possible[card.order].only()) {
                    let i = usize::from(id.suit_index * 5 + id.rank - 1);
                    known[i] += 1;
                    if possible[card.order].len() > 1 {
                        hidden_from[i] |= 1 << card.owner;
                    }
                }
            }
            let mut changed = false;
            for hand in &state.hands {
                for &o in hand {
                    let card = &state.deck[o];
                    let visible = card.identity.or_else(|| possible[o].only());
                    let next = select(possible[o], |id| {
                        let i = usize::from(id.suit_index * 5 + id.rank - 1);
                        known[i] < id.copies()
                            || visible == Some(id)
                            || hidden_from[i] & (1 << card.owner) != 0
                    });
                    changed |= possible[o] != next;
                    possible[o] = next;
                }
            }
            if !changed {
                break;
            }
        }
        for &o in state.hands.iter().flatten() {
            let t = &mut self.thoughts[o];
            t.possible = possible[o];
            t.inferred = t.inferred.intersect(t.possible);
            if t.inferred.is_empty() {
                t.inferred = t.possible;
                t.finesse = None;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn interpret(
        &mut self,
        giver: usize,
        target: usize,
        clue: Clue,
        list: &[usize],
        o: usize,
        chop: bool,
        old: bool,
    ) {
        self.thoughts[o].first_chop |= chop && !old;
        let possible = self.thoughts[o].possible;
        let mut direct = select(possible, |id| self.state.is_playable(id));
        if chop {
            direct = direct.union(select(possible, |id| {
                (self.state.is_critical(id) && (clue.kind == 1 || id.rank != 5))
                    || (clue.kind == 1 && id.rank == 2 && !self.state.is_basic_trash(id))
            }));
        }
        // Every intervening player can see the focus except its owner. A blind
        // response must be inferred from that view, never from their own draw.
        if self.level >= 2 && !old && !chop {
            if let Some(id) = self.state.deck[o].identity {
                let next_rank = self.state.stacks[usize::from(id.suit_index)] + 1;
                if id.rank == next_rank + 1 {
                    let needed = Identity {
                        suit_index: id.suit_index,
                        rank: next_rank,
                    };
                    let mut seat = (giver + 1) % self.state.hands.len();
                    while seat != target {
                        let connector = self.state.hands[seat].iter().copied().find(|&n| {
                            !self.state.deck[n].clued && self.thoughts[n].finesse.is_none()
                        });
                        if let Some(n) = connector.filter(|&n| {
                            self.state.deck[n].identity.is_none_or(|v| v == needed)
                                && self.thoughts[n].possible.contains(needed)
                        }) {
                            self.thoughts[n].inferred = IdentitySet::singleton(needed);
                            self.thoughts[n].finesse = Some(self.state.turn);
                            direct = direct.union(IdentitySet::singleton(id));
                            break;
                        }
                        seat = (seat + 1) % self.state.hands.len();
                    }
                }
            }
        }
        if !direct.is_empty() && !old {
            self.thoughts[o].inferred = direct;
        }
        // Basic Good Touch removes played and discarded-through identities
        // from the convention layer when useful identities remain.
        for &n in list {
            let useful = select(self.thoughts[n].inferred, |id| {
                !self.state.is_basic_trash(id)
            });
            if !useful.is_empty() {
                self.thoughts[n].inferred = useful;
            }
        }
    }
}

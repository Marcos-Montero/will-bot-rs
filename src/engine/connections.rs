//! Symmetric finesse connections on clues to the observing seat.
//! Adapted from Will-Bot's connecting-cards, update-wcs and update-turn.
use super::beliefs::Thought;
use crate::model::{Clue, Event, Identity, IdentitySet, State};

#[derive(Clone, Debug)]
struct Waiting {
    focus: usize,
    connector: usize,
    reacting: usize,
    needed: Identity,
    inference: Identity,
    played: bool,
    following: Vec<(usize, Identity)>,
}

#[derive(Clone, Default, Debug)]
pub struct Connections {
    waiting: Vec<Waiting>,
    identified: Vec<(usize, IdentitySet)>,
    bluffs: Vec<usize>,
}

impl Connections {
    pub fn is_bluff(&self, order: usize) -> bool {
        self.bluffs.contains(&order)
    }

    /// Called after literal clues, copy elimination and direct clue interpretation.
    pub fn update(
        &mut self,
        state: &State,
        thoughts: &mut [Thought],
        event: &Event,
        focus: Option<(usize, bool, bool)>,
    ) {
        match (event, focus) {
            (
                Event::Clue {
                    giver,
                    target,
                    clue,
                    ..
                },
                Some((order, false, false)),
            ) if state.level >= 2 && *target == state.seat => {
                self.find_finesses(state, thoughts, *giver, *clue, order);
            }
            (
                Event::Clue {
                    giver,
                    target,
                    clue,
                    ..
                },
                Some((order, chop, false)),
            ) if state.level >= 11
                && *target != state.seat
                && state.next_player(*giver) == state.seat =>
            {
                self.find_bluff(state, thoughts, *clue, order, chop);
            }
            (
                Event::Play {
                    player_index,
                    order,
                    suit_index,
                    rank,
                },
                _,
            ) => {
                self.bluffs.retain(|o| o != order);
                self.waiting.retain_mut(|w| {
                    if *order == w.focus {
                        return false;
                    }
                    if w.reacting == *player_index && w.connector == *order {
                        w.played = w.needed
                            == (Identity {
                                suit_index: *suit_index,
                                rank: *rank,
                            });
                        return w.played;
                    }
                    true
                });
            }
            (Event::Discard { order, .. }, _) => {
                self.bluffs.retain(|o| o != order);
                self.waiting
                    .retain(|w| w.focus != *order && w.connector != *order);
            }
            (
                Event::Turn {
                    current_player_index,
                    ..
                },
                _,
            ) => {
                let previous =
                    (current_player_index + state.player_count() - 1) % state.player_count();
                // Finishing the connector's action is the demonstration. Until this
                // point their draw and any other player's visible copies are ordinary
                // private eliminations on the focused card.
                let mut demonstrated: Vec<(usize, IdentitySet)> = Vec::new();
                self.waiting.retain_mut(|w| {
                    if !state.deck[w.focus].possible.contains(w.inference) {
                        return false;
                    }
                    if previous != w.reacting {
                        return true;
                    }
                    if w.played {
                        let id = IdentitySet::singleton(w.inference);
                        if let Some((_, ids)) =
                            demonstrated.iter_mut().find(|(order, _)| *order == w.focus)
                        {
                            *ids = ids.union(id);
                        } else {
                            demonstrated.push((w.focus, id));
                        }
                    }
                    if w.played && !w.following.is_empty() {
                        (w.connector, w.needed) = w.following.remove(0);
                        w.played = false;
                        return true;
                    }
                    if !w.played {
                        let t = &mut thoughts[w.focus];
                        t.inferred = t.inferred.subtract(IdentitySet::singleton(w.inference));
                    }
                    false
                });
                for (focus, ids) in demonstrated {
                    self.waiting
                        .retain(|w| w.focus != focus || ids.contains(w.inference));
                    if ids.only().is_some()
                        && self.identified.iter().all(|(order, _)| *order != focus)
                    {
                        self.identified.push((focus, ids));
                    }
                }
            }
            _ => {}
        }

        // update_turn rewinds with identify(infer=true) for a unique demonstration
        // in our hand. In particular this can reinstate an identity already removed
        // by visible-copy elimination. Do not write it into the physical deck.
        self.identified.retain(|(focus, ids)| {
            if !state.hands[state.seat].contains(focus)
                || state.deck[*focus].possible.intersect(*ids).is_empty()
            {
                return false;
            }
            let thought = &mut thoughts[*focus];
            thought.possible = thought.possible.union(*ids);
            thought.inferred = *ids;
            true
        });
    }

    fn find_finesses(
        &mut self,
        state: &State,
        thoughts: &mut [Thought],
        giver: usize,
        clue: Clue,
        focus: usize,
    ) {
        let mut reacting = state.next_player(giver);
        while reacting != state.seat {
            let mut stacks = state.stacks.clone();
            let mut layers = Vec::new();
            for &order in &state.hands[reacting] {
                if state.deck[order].clued
                    || thoughts[order].finesse.is_some()
                    || thoughts[order].chop_moved
                {
                    continue;
                }
                let Some(id) = state.deck[order].identity else {
                    break;
                };
                let stack = &mut stacks[usize::from(id.suit_index)];
                if id.rank != *stack + 1 {
                    break;
                }
                let inference = Identity {
                    suit_index: id.suit_index,
                    rank: id.rank + 1,
                };
                layers.push((order, id));
                if clue.matches(inference)
                    && state.deck[focus].possible.contains(inference)
                    && state.max_ranks[usize::from(id.suit_index)] >= inference.rank
                {
                    if !self
                        .waiting
                        .iter()
                        .any(|w| w.focus == focus && w.inference == inference)
                    {
                        let (connector, needed) = layers[0];
                        self.waiting.push(Waiting {
                            focus,
                            connector,
                            reacting,
                            needed,
                            inference,
                            played: false,
                            following: layers[1..].to_vec(),
                        });
                        let t = &mut thoughts[focus];
                        t.inferred = t
                            .inferred
                            .union(IdentitySet::singleton(inference).intersect(t.possible));
                    }
                    break;
                }
                // A hidden layer has to be currently playable in the same hand.
                // Hypothetical stacks advance only in this connection candidate.
                if state.level < 5 {
                    break;
                }
                *stack = id.rank;
            }
            reacting = state.next_player(reacting);
        }
    }

    fn find_bluff(
        &mut self,
        state: &State,
        thoughts: &mut [Thought],
        clue: Clue,
        focus: usize,
        chop: bool,
    ) {
        let Some(id) = state.deck[focus].identity else {
            return;
        };
        let needed = Identity {
            suit_index: id.suit_index,
            rank: state.stacks[usize::from(id.suit_index)] + 1,
        };
        let intermediate = state.level >= 13 && id.rank == 3
            || clue.kind == 0 && id.rank == 4 && state.is_critical(id);
        if id.rank <= needed.rank
            || !(id.rank == needed.rank + 1 || intermediate && id.rank == needed.rank + 2)
        {
            return;
        }
        if chop
            && (clue.kind == 1 && (id.rank == 2 || id.rank == 5)
                || state.is_critical(id) && !intermediate)
        {
            return;
        }
        if state.hands.iter().flatten().any(|&o| {
            o != focus
                && state.deck[o].clued
                && state.deck[o]
                    .identity
                    .or_else(|| thoughts[o].inferred.only())
                    == Some(needed)
        }) {
            return;
        }
        let hand = &state.hands[state.seat];
        if hand.iter().any(|&o| {
            thoughts[o].finesse.is_some_and(|turn| turn < state.turn)
                && thoughts[o].possible.contains(needed)
        }) {
            return;
        }
        let Some(order) = hand.iter().copied().find(|&o| {
            !state.deck[o].clued
                && !thoughts[o].chop_moved
                && thoughts[o].finesse.is_none_or(|turn| turn == state.turn)
        }) else {
            return;
        };
        let blind = &thoughts[order];
        let compatible: IdentitySet = blind
            .possible
            .iter()
            .filter(|&v| {
                let next_card = Identity {
                    suit_index: v.suit_index,
                    rank: v.rank + 1,
                };
                state.is_playable(v)
                    && (v.rank == 5
                        || clue.kind == 1 && clue.value != next_card.rank
                        || !state.deck[focus].possible.contains(next_card))
            })
            .collect();
        if compatible.is_empty() {
            return;
        }
        let true_finesse = blind.possible.contains(needed);
        let inferred = if true_finesse && !intermediate {
            IdentitySet::singleton(needed)
        } else if true_finesse {
            compatible.union(IdentitySet::singleton(needed))
        } else {
            compatible
        };
        thoughts[order].inferred = inferred;
        thoughts[order].finesse = Some(state.turn);
        self.bluffs.push(order);
        thoughts[focus].inferred = thoughts[focus]
            .possible
            .iter()
            .filter(|v| v.suit_index == id.suit_index && v.rank >= needed.rank && v.rank <= id.rank)
            .collect();
    }
}

//! Referential focus, locked clues and permission signals from interpret-clue.js.
use super::{bit, Game, Rules};
use crate::model::{Clue, Event, Identity, IdentitySet};

impl Game {
    fn refer(&self, seat: usize, fresh: &[usize], right: bool) -> usize {
        let hand = &self.state.hands[seat];
        let indices = fresh.iter().map(|o| {
            let from = hand.iter().position(|x| x == o).unwrap();
            (1..=hand.len())
                .map(|d| {
                    if right {
                        (from + d) % hand.len()
                    } else {
                        (from + hand.len() - d) % hand.len()
                    }
                })
                .find(|&i| fresh.contains(&hand[i]) || !self.touched(hand[i]))
                .unwrap()
        });
        let index = if right { indices.max() } else { indices.min() }.unwrap();
        hand[index]
    }

    fn next_unclued(&self, seat: usize, fresh: &[usize]) -> usize {
        let hand = &self.state.hands[seat];
        let index = fresh
            .iter()
            .map(|o| {
                let start = hand.iter().position(|x| x == o).unwrap();
                (1..=hand.len())
                    .map(|d| (start + d) % hand.len())
                    .find(|&i| !self.state.deck[hand[i]].clued)
                    .unwrap_or(0)
            })
            .min()
            .unwrap();
        hand[index]
    }

    pub(super) fn clue(
        &mut self,
        old: &Game,
        giver: usize,
        target: usize,
        clue: Clue,
        list: &[usize],
        mut fix: bool,
    ) -> Result<(), String> {
        let hand = self.state.hands[target].clone();
        let fresh = hand
            .iter()
            .copied()
            .filter(|o| list.contains(o) && !old.state.deck[*o].clued)
            .collect::<Vec<_>>();
        let has_new_play = hand
            .iter()
            .any(|&o| self.playable(&self.common, o) && !old.playable(&old.common, o));
        let newly_playable_touched = hand.iter().all(|&o| {
            !self.playable(&self.common, o) || old.playable(&old.common, o) || fresh.contains(&o)
        });
        let loaded = self.loaded(&self.common, target);
        self.last_move = "reveal";
        if self.rules == Rules::Referential {
            let trash_push = !fix
                && fresh.iter().all(|&o| {
                    self.common.thoughts[o]
                        .possible
                        .iter()
                        .all(|i| self.state.is_basic_trash(i))
                });
            if !fix
                && !trash_push
                && !fresh.is_empty()
                && (self.state.in_endgame()
                    || usize::from(self.state.max_score() - self.state.score())
                        <= self.state.variant.suits())
            {
                let focus = if clue.kind == 0 {
                    self.refer(target, &fresh, false)
                } else {
                    fresh[0]
                };
                let useful = self.common.thoughts[focus]
                    .possible
                    .iter()
                    .filter(|&id| {
                        !self.state.is_basic_trash(id) && (clue.kind != 1 || id.rank == clue.value)
                    })
                    .collect::<IdentitySet>();
                let duplicated = useful.iter().all(|id| {
                    self.state.hands.iter().enumerate().any(|(p, h)| {
                        p != target
                            && h.iter().copied().any(|o| {
                                self.touched(o)
                                    && self.identity(&self.players[self.state.seat], o, false)
                                        == Some(id)
                            })
                    })
                });
                if duplicated
                    && !useful.is_empty()
                    && self
                        .identity(&self.common, focus, true)
                        .is_none_or(|id| !self.state.is_basic_trash(id))
                {
                    let card = &mut self.common.thoughts[focus];
                    card.inferred = card
                        .inferred
                        .iter()
                        .filter(|&id| !self.state.is_basic_trash(id))
                        .collect();
                    card.certain_finessed = true;
                    card.reset = false;
                    return Ok(());
                }
            }
            let previously_loaded = old.called_discard(target)
                || hand.iter().any(|&o| {
                    old.symmetric_playable(&old.common, o) || old.common.trash(&old.state, o)
                });
            if fresh.is_empty() {
                if (!fix && previously_loaded) || !loaded {
                    let order = list.iter().max().ok_or("RefSieve reclue has no touched target")?;
                    self.last_move =
                        if self.target_play(giver, target, *order, &fresh) {
                            "reclue"
                        } else {
                            "none (clue)"
                        };
                }
                return Ok(());
            }
            if (!fix && previously_loaded)
                || trash_push
                || (!fix && clue.kind == 0 && (!loaded || newly_playable_touched))
            {
                let focus = self.refer(
                    target,
                    &fresh,
                    previously_loaded && clue.kind == 1 && !trash_push,
                );
                if self.common.thoughts[focus].called_to_play
                    || self.common.thoughts[focus].finesse.is_some()
                    || self.discard_calls & bit(focus) != 0
                {
                    self.last_move = "none (clue)";
                } else {
                    self.last_move = if self.target_play(giver, target, focus, &fresh) {
                        "ref play"
                    } else {
                        "none (clue)"
                    };
                }
            } else if fix || loaded {
                if !fix && clue.kind == 1 && newly_playable_touched {
                    self.common.thoughts[fresh[0]].focused = true;
                }
            } else {
                let focus = fresh[0];
                self.common.thoughts[focus].focused = true;
                if let Some(o) = hand
                    .iter()
                    .skip_while(|&&o| o != focus)
                    .skip(1)
                    .copied()
                    .find(|&o| !self.state.deck[o].clued)
                {
                    self.call_discard(o);
                    self.last_move = "ref dc";
                } else {
                    self.lock_hand(target);
                }
            }
            return Ok(());
        }

        if let Some(Event::Play { order, .. }) = old.last_action(giver) {
            let id = old.state.deck[*order].identity.unwrap();
            for &o in &fresh {
                let prev = &old.common.thoughts[o];
                if (prev.called_to_play || prev.finesse.is_some())
                    && self.common.thoughts[o].possible.contains(id)
                {
                    let t = &mut self.common.thoughts[o];
                    t.inferred = IdentitySet::singleton(id);
                    t.called_to_play = false;
                    t.finesse = None;
                    t.certain_finessed = true;
                    t.reset = true;
                    fix = true;
                }
            }
        }
        let trash_push =
            !fix && !fresh.is_empty() && fresh.iter().all(|&o| self.common.trash(&self.state, o));
        let trash = self.state.hands[target]
            .iter()
            .any(|&o| self.common.trash(&self.state, o));
        if self.locked(&self.common, giver) {
            let free = hand.iter().copied().find(|&o| !self.saved(o));
            if clue.kind == 0 && fresh.contains(&hand[0]) {
                let target_id = Identity {
                    suit_index: clue.value,
                    rank: self.common.hypo_stacks[clue.value as usize] + 1,
                };
                let card = &mut self.common.thoughts[hand[0]];
                card.inferred = card.inferred.intersect(IdentitySet::singleton(target_id));
                if let Some(o) = free {
                    self.call_discard(o);
                }
            } else if !trash && !self.called_discard(target) {
                if clue.kind == 1 && !fresh.is_empty() {
                    let o = self.next_unclued(target, &fresh);
                    if !fresh.iter().all(|&x| x == o) {
                        self.call_discard(o);
                    }
                } else if let Some(o) = free {
                    self.call_discard(o);
                }
            }
            self.last_move = "locked clue";
            return Ok(());
        }

        let new_trash = !trash_push
            && hand.iter().any(|&o| {
                self.state.deck[o].clued
                    && self.common.trash(&self.state, o)
                    && !old.common.trash(&old.state, o)
            });
        if fix || (list.len() != fresh.len() && (has_new_play || new_trash)) {
            return Ok(());
        }
        if list
            .iter()
            .all(|&o| old.state.deck[o].clues.iter().any(|r| r.clue == clue))
        {
            for o in hand {
                if !self.saved(o) {
                    self.call_discard(o);
                }
            }
            self.last_move = "trash dump";
            return Ok(());
        }
        if fresh.is_empty() {
            self.call_discard(hand[0]);
            self.last_move = "fill in";
            return Ok(());
        }
        if clue.kind == 0 || trash_push {
            let o = self.refer(target, &fresh, true);
            if o == hand[0] && !loaded {
                self.lock_hand(target);
                return Ok(());
            }
            let mut ids = self.playable_ids();
            if loaded {
                ids = self
                    .common
                    .hypo_stacks
                    .iter()
                    .enumerate()
                    .map(|(s, &r)| Identity {
                        suit_index: s as u8,
                        rank: r + 1,
                    })
                    .collect();
                for &unk in &hand {
                    if self.common.unknown_plays & bit(unk) == 0 {
                        continue;
                    }
                    for inf in self.common.thoughts[unk]
                        .inferred
                        .iter()
                        .filter(|i| i.rank < 5)
                    {
                        let after = Identity {
                            rank: inf.rank + 1,
                            ..inf
                        };
                        ids = ids.union(IdentitySet::singleton(after));
                        self.waiting
                            .push(super::connections::Waiting::playful(o, after, unk, inf));
                    }
                }
            }
            self.call_play(o, ids);
            self.common.thoughts[o].focused = true;
            self.last_move = "ref play";
        } else if self.common.thoughts[fresh[0]]
            .inferred
            .iter()
            .all(|id| self.state.is_playable(id))
        {
            self.common.thoughts[fresh[0]].focused = true;
        } else if hand
            .iter()
            .any(|&o| self.symmetric_playable(&self.common, o) || self.common.trash(&self.state, o))
        {
            let ids = self.playable_ids();
            if ids.iter().any(|id| id.rank == clue.value) {
                let c = &mut self.common.thoughts[fresh[0]];
                c.focused = true;
                c.inferred = c.inferred.intersect(ids);
            }
        } else {
            let o = self.next_unclued(target, &fresh);
            if fresh.contains(&o) {
                self.last_move = "lock";
            } else {
                self.call_discard(o);
                self.last_move = "ref dc";
            }
        }
        Ok(())
    }

    pub(super) fn last_action(&self, actor: usize) -> Option<&Event> {
        self.state.history.iter().rev().find(|e| match *e {
            Event::Clue { giver, .. } => *giver == actor,
            Event::Discard { player_index, .. } | Event::Play { player_index, .. } => {
                *player_index == actor
            }
            _ => false,
        })
    }
}

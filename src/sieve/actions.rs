//! Unlock promises, sarcastic transfers and the Playful Sieve slot-one promise.
use super::{bit, Game, Rules};
use crate::engine::elimination::{Link, View};
use crate::model::{Event, Identity, IdentitySet};

impl Game {
    pub(super) fn sarcastics(&self, view: &View, seat: usize, id: Identity) -> Vec<usize> {
        let hand = &self.state.hands[seat];
        let known = hand
            .iter()
            .copied()
            .filter(|&o| view.thoughts[o].possibilities().only() == Some(id))
            .collect::<Vec<_>>();
        if !known.is_empty() {
            return known;
        }
        hand.iter()
            .copied()
            .filter(|&o| {
                let c = &view.thoughts[o];
                (self.state.deck[o].clued || c.hidden)
                    && c.possible.contains(id)
                    && c.inferred.only().is_none_or(|i| i.rank >= id.rank)
                    && c.info_lock.is_none_or(|s| s.contains(id))
            })
            .collect()
    }

    fn sarcastic_target(
        &self,
        common: &View,
        actor: usize,
        id: Identity,
        oldest: bool,
    ) -> Option<Vec<usize>> {
        let s = &self.state;
        let me = &self.players[s.seat];
        for offset in 0..s.player_count() {
            let seat = (s.seat + offset) % s.player_count();
            if seat == actor {
                continue;
            }
            let candidates = self.sarcastics(common, seat, id);
            let actual_match = |&o: &usize| self.identity(me, o, seat == s.seat) == Some(id);
            if if oldest {
                candidates.iter().min().is_some_and(actual_match)
            } else {
                candidates.iter().any(actual_match)
            } {
                return Some(candidates);
            }
        }
        None
    }

    fn transfer(&mut self, old: &Game, actor: usize, id: Identity) {
        let s = &old.state;
        let old_model: &Game = if self.rules == Rules::Referential {
            old
        } else {
            self
        };
        let me = &old_model.players[s.seat];
        let unknown = !old_model
            .state
            .hands
            .iter()
            .flatten()
            .copied()
            .any(|o| old_model.identity(me, o, false) == Some(id));
        let general = if self.rules == Rules::Referential && s.is_playable(id) {
            None
        } else if !unknown {
            old_model.sarcastic_target(&old_model.common, actor, id, false)
        } else if actor != s.seat {
            Some(old_model.sarcastics(me, s.seat, id))
        } else {
            None
        };
        let lock = general.as_ref().is_some_and(|cards| cards.len() != 1)
            && s.player_count() == 2
            && old_model.locked(&old_model.common, actor)
            && !old_model.last_was_lock[s.next_player(actor)];
        let ids = IdentitySet::singleton(id);
        if let Some(cards) = general {
            for &o in &cards {
                self.pending_notes |= bit(o);
                let c = &mut self.common.thoughts[o];
                c.inferred = if cards.len() == 1 {
                    ids
                } else {
                    c.inferred.union(ids)
                };
                c.trash = false;
            }
            if cards.len() > 1 {
                self.common.links.push(Link {
                    orders: cards,
                    identities: ids,
                    promised: true,
                });
            }
            if lock {
                self.lock_hand(s.next_player(actor));
            }
        }
        if self.rules == Rules::Referential {
            // The upstream helper searches the hand as it stood before this discard.
            // A self-discard may therefore select the card that just left the hand.
            let explicit = old.sarcastic_target(&self.common, actor, id, true);
            let fallback = explicit.is_none();
            let target = explicit
                .and_then(|cards| cards.first().copied())
                .or_else(|| {
                    old.sarcastics(&old.players[s.seat], s.seat, id)
                        .into_iter()
                        .min()
                });
            if let Some(o) = target {
                self.pending_notes |= bit(o);
                let c = &mut self.common.thoughts[o];
                c.inferred = ids;
                if fallback {
                    c.trash = false;
                }
            }
        }
    }

    pub(super) fn unlock(&self, actor: usize, order: usize, id: Identity) -> Option<usize> {
        if self.common.thoughts[order].possibilities().only().is_none() || id.rank == 5 {
            return None;
        }
        let s = &self.state;
        let mut plays: Vec<_> = s.hands[actor]
            .iter()
            .copied()
            .filter(|&o| self.playable(&self.common, o))
            .collect();
        // An inference from a convention need not have a literal reasoning
        // turn. JS's stable sort treats comparison with that entry as equal.
        plays.sort_by(|&a, &b| match (self.reasoning[a], self.reasoning[b]) {
            (0, _) | (_, 0) => std::cmp::Ordering::Equal,
            (a, b) => a.cmp(&b),
        });
        if plays.first() == Some(&order)
            && !self.called_discard(actor)
            && !s.hands[actor].iter().any(|&o| self.common.trash(s, o))
        {
            return None;
        }
        let target = s.next_player(actor);
        let hand = &s.hands[target];
        let next = Identity {
            rank: id.rank + 1,
            ..id
        };
        if let Some(o) = hand
            .iter()
            .copied()
            .find(|&o| self.common.thoughts[o].possibilities().only() == Some(next))
        {
            return Some(o);
        }
        let plausible = hand
            .iter()
            .copied()
            .filter(|&o| {
                s.deck[o].clued
                    && s.deck[o].clues.iter().any(|r| {
                        if r.clue.kind == 1 {
                            r.clue.value == next.rank
                        } else {
                            r.clue.value == next.suit_index
                        }
                    })
            })
            .collect::<Vec<_>>();
        let mut skipped = 0;
        for &o in hand.iter().rev() {
            if self.common.thoughts[o].inferred.contains(next)
                && (plausible.is_empty() || plausible.contains(&o) || skipped >= plausible.len())
            {
                if skipped == self.shifts[order] {
                    return Some(o);
                }
                skipped += 1;
            }
        }
        None
    }

    pub(super) fn card_action(
        &mut self,
        old: &Game,
        event: &Event,
        actor: usize,
        order: usize,
        id: Identity,
    ) {
        let os = &old.state;
        let other = os.next_player(actor);
        let hand = &os.hands[other];
        let played = matches!(event, Event::Play { .. });
        self.last_move = if played { "play" } else { "discard" };
        if !played && os.deck[order].clued && !self.state.is_basic_trash(id) {
            // RefSieve starts the successful sarcastic interpretation from the
            // pre-discard common player, so its provisional restore is superseded.
            if self.rules == Rules::Playful || matches!(event, Event::Discard { failed: true, .. })
            {
                self.common.restore(id);
            }
            if matches!(event, Event::Discard { failed: false, .. }) {
                self.transfer(old, actor, id);
                self.last_move = "sarcastic discard";
            }
        }
        if self.rules == Rules::Referential && os.player_count() != 2 {
            for &o in &os.hands[actor] {
                if self.discard_calls & bit(o) != 0 {
                    self.pending_notes |= bit(o);
                    self.discard_calls &= !bit(o);
                }
            }
            return;
        }
        let Some(&chop) = hand.first() else { return };
        if old.locked(&old.common, other) {
            let unlock = if played {
                old.unlock(actor, order, id)
            } else {
                None
            };
            if let Some(o) = unlock {
                let next = Identity {
                    rank: id.rank + 1,
                    ..id
                };
                let delayed = os.hands[actor]
                    .iter()
                    .any(|&o| old.common.thoughts[o].possibilities().only() == Some(next))
                    && hand.iter().any(|&o| {
                        old.common.thoughts[o]
                            .inferred
                            .iter()
                            .any(|i| i.suit_index == next.suit_index && i.rank > next.rank)
                    });
                if !delayed && self.common.thoughts[o].possible.contains(next) {
                    self.common.thoughts[o].inferred = IdentitySet::singleton(next);
                    self.shifts.fill(0);
                    self.last_move = "unlock";
                }
            } else {
                for &o in &os.hands[actor] {
                    if o != order && old.playable(&old.common, o) {
                        self.shifts[o] += 1;
                    }
                }
            }
        } else if played {
            self.shifts.fill(0);
        }

        if self.rules == Rules::Referential {
            if !played && !self.loaded(&self.common, other) && !self.called_discard(other) {
                self.permission |= bit(chop);
            }
            return;
        }
        if old.locked(&old.common, other) || old.called_discard(other) {
            return;
        }
        if played {
            let connects = old.common.thoughts[order].inferred.iter().all(|inf| {
                hand.iter().any(|&o| {
                    old.common.thoughts[o].inferred.iter().all(|i| {
                        os.is_playable(i)
                            || i.suit_index == inf.suit_index
                                && i.rank == os.stacks[i.suit_index as usize] + 2
                    })
                })
            });
            if os.clue_tokens <= 0 || old.loaded(&old.common, other) || connects {
                return;
            }
        } else if old.loaded(&old.common, other) {
            return;
        }
        let ids = if played && old.common.thoughts[order].inferred.len() != 1 {
            old.playable_ids()
        } else {
            self.playable_ids()
        };
        self.call_play(chop, ids);
        self.last_move = "slot one play";
    }
}

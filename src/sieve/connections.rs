//! Known cards, prompts, finesses and delayed plays in Referential Sieve.
use super::{Game, Rules};
use crate::model::{Event, Identity, IdentitySet};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Known,
    Playable,
    Prompt,
    Finesse,
}
#[derive(Clone, Copy)]
struct Step {
    order: usize,
    id: Identity,
    kind: Kind,
    old: IdentitySet,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Ignore {
    turn: usize,
    order: usize,
    suit: u8,
}
#[derive(Clone)]
pub(super) struct Waiting {
    focus: usize,
    inference: Identity,
    path: Vec<Step>,
    symmetric: bool,
    turn: usize,
}

impl Waiting {
    pub(super) fn playful(focus: usize, inference: Identity, order: usize, id: Identity) -> Self {
        Self {
            focus,
            inference,
            path: vec![Step {
                order,
                id,
                kind: Kind::Playable,
                old: IdentitySet(0),
            }],
            symmetric: false,
            turn: 0,
        }
    }
}
impl Game {
    fn connector(
        &self,
        seat: usize,
        id: Identity,
        exclude: &[usize],
        fresh: &[usize],
        direct: bool,
        own: bool,
    ) -> Option<Step> {
        let hand = &self.state.hands[seat];
        let make = |order: usize, kind| Step {
            order,
            kind,
            id,
            old: self.common.thoughts[order].inferred,
        };
        let known = hand
            .iter()
            .copied()
            .find(|&o| !exclude.contains(&o) && self.identity(&self.common, o, true) == Some(id));
        if let Some(o) = known.filter(|_| !own) {
            return Some(make(o, Kind::Known));
        }
        let playable = hand.iter().copied().find(|&o| {
            let c = if own {
                &self.players[seat].thoughts[o]
            } else {
                &self.common.thoughts[o]
            };
            let ids = if own { c.inferred } else { c.possible };
            (own || !exclude.contains(&o))
                && (c.called_to_play
                    || c.finesse.is_some()
                    || ids.iter().all(|i| self.state.is_playable(i)))
                && c.inferred.contains(id)
        });
        if let Some(o) = playable {
            return (self.state.deck[o].identity == Some(id) || own && seat == self.state.seat)
                .then(|| make(o, Kind::Playable));
        }
        if direct {
            return None;
        }
        let prompt = hand.iter().rev().copied().find(|&o| {
            let c = &self.common.thoughts[o];
            self.state.deck[o].clued
                && !fresh.contains(&o)
                && !exclude.contains(&o)
                && c.possible.contains(id)
                && c.info_lock.is_none_or(|x| x.contains(id))
                && c.inferred.only().is_none_or(|i| i == id)
                && self.state.deck[o]
                    .clues
                    .iter()
                    .any(|r| r.clue.possibilities(self.state.variant).contains(id))
        });
        let (o, kind) = if let Some(o) = prompt {
            (o, Kind::Prompt)
        } else {
            (
                hand.iter()
                    .copied()
                    .find(|&o| !exclude.contains(&o) && !self.touched(o))?,
                Kind::Finesse,
            )
        };
        (self.state.deck[o].identity == Some(id) || own && seat == self.state.seat)
            .then(|| make(o, kind))
    }

    fn connect(
        &self,
        giver: usize,
        target: usize,
        focus: usize,
        id: Identity,
        fresh: &[usize],
        own: bool,
    ) -> Option<Vec<Step>> {
        let mut rank = self.state.stacks[id.suit_index as usize] + 1;
        if rank > id.rank {
            return None;
        }
        let mut player = self.state.next_player(giver);
        let mut looped = false;
        let mut path = vec![];
        let mut used = vec![focus];
        let unknown = self.common.thoughts[focus].possibilities().only().is_none();
        let in_between = (self.state.seat + self.state.player_count() - giver)
            % self.state.player_count()
            < (target + self.state.player_count() - giver) % self.state.player_count()
            && self.state.seat != giver;
        while rank < id.rank {
            let needed = Identity { rank, ..id };
            if let Some(step) = self
                .connector(
                    player,
                    needed,
                    &used,
                    fresh,
                    unknown && player == target || own && player == giver,
                    false,
                )
                .filter(|step| {
                    !self.ignores.iter().any(|ign| {
                        ign.turn == self.state.turn
                            && ign.suit == id.suit_index
                            && ign.order == step.order
                            && rank == self.state.stacks[id.suit_index as usize] + 1
                    })
                })
            {
                used.push(step.order);
                path.push(step);
                rank += 1;
                looped = false;
            }
            if player == target {
                if own && (!unknown || in_between) {
                    if let Some(step) = self.connector(
                        self.state.seat,
                        needed,
                        &used[1..],
                        fresh,
                        unknown && self.state.seat == target,
                        true,
                    ) {
                        used.push(step.order);
                        path.push(step);
                        rank += 1;
                        looped = false;
                        player = self.state.next_player(self.state.seat);
                        continue;
                    }
                }
                if unknown || looped {
                    break;
                }
                looped = true;
            }
            player = self.state.next_player(player);
        }
        (rank == id.rank).then_some(path)
    }

    pub(super) fn target_play(
        &mut self,
        giver: usize,
        target: usize,
        focus: usize,
        fresh: &[usize],
    ) -> bool {
        let actual = self.common.thoughts[focus]
            .possible
            .only()
            .or(self.state.deck[focus].identity);
        let mut matches: Vec<_> = self.common.thoughts[focus]
            .inferred
            .iter()
            .filter_map(|id| {
                self.connect(giver, target, focus, id, fresh, false)
                    .map(|p| (id, p))
            })
            .collect();
        if let Some(id) = actual.filter(|i| !matches.iter().any(|(inf, _)| inf == i)) {
            if giver == self.state.seat {
                return false;
            }
            let Some(path) = self.connect(giver, target, focus, id, fresh, true) else {
                return false;
            };
            matches.push((id, path));
        }
        let ids = matches.iter().map(|(i, _)| *i).collect::<IdentitySet>();
        let mut assignments = vec![IdentitySet(0); self.state.deck.len()];
        for (inference, path) in matches {
            let symmetric = actual.is_some_and(|id| id != inference);
            if !symmetric {
                for step in &path {
                    assignments[step.order] =
                        assignments[step.order].union(IdentitySet::singleton(step.id));
                    if step.kind == Kind::Finesse {
                        let c = &mut self.common.thoughts[step.order];
                        c.sieve_old_finesse = Some((c.inferred, c.chop_moved));
                        c.mark_finesse(self.state.turn);
                        c.chop_moved = false;
                        c.called_to_play = false;
                        self.discard_calls &= !super::bit(step.order);
                        c.first_touch = Some((giver, self.state.turn));
                    }
                }
            }
            if !path.is_empty() {
                self.waiting.push(Waiting {
                    focus,
                    inference,
                    path,
                    symmetric,
                    turn: self.state.turn,
                });
            }
        }
        for (o, ids) in assignments
            .into_iter()
            .enumerate()
            .filter(|(_, ids)| !ids.is_empty())
        {
            let c = &mut self.common.thoughts[o];
            c.inferred = if self.superpositions & super::bit(o) != 0 {
                c.inferred.union(ids)
            } else {
                c.inferred.intersect(ids)
            };
            self.superpositions |= super::bit(o);
        }
        let previous = self.common.thoughts[focus].inferred;
        self.call_play(focus, ids);
        if self.superpositions & super::bit(focus) != 0 {
            self.common.thoughts[focus].inferred = previous.union(ids);
        }
        self.superpositions |= super::bit(focus);
        let c = &mut self.common.thoughts[focus];
        c.info_lock = Some(c.possible.intersect(ids));
        c.focused |= self.state.deck[focus]
            .clues
            .last()
            .is_some_and(|r| r.turn == self.state.turn && r.giver == giver);
        if !self.state.deck[focus].clued {
            c.first_touch = Some((giver, self.state.turn));
        }
        true
    }

    pub(super) fn connects_through(&self, order: usize) -> bool {
        self.waiting
            .iter()
            .any(|waiting| waiting.path.iter().any(|step| step.order == order))
    }

    pub(super) fn disproved(&self) -> Vec<(usize, Identity)> {
        self.waiting
            .iter()
            .filter(|wc| {
                self.state.deck[wc.focus]
                    .identity
                    .is_some_and(|id| id != wc.inference)
            })
            .map(|wc| (wc.focus, wc.inference))
            .collect()
    }
    pub(super) fn update_connections(&mut self) {
        let actor =
            (self.state.current_player + self.state.player_count() - 1) % self.state.player_count();
        let event = self.last_action(actor).cloned();
        let all = std::mem::take(&mut self.waiting);
        for mut wc in all {
            let step = wc.path[0];
            if self.state.deck[step.order].owner != actor {
                self.waiting.push(wc);
                continue;
            }
            let right_play = matches!(event,Some(Event::Play{order,suit_index,rank,..}) if order==step.order && step.id==Identity{suit_index,rank});
            if right_play {
                wc.path.remove(0);
                if !wc.path.is_empty() {
                    self.waiting.push(wc);
                }
                continue;
            }
            let retained = self.state.hands[actor].contains(&step.order);
            if self.rules == Rules::Referential
                && retained
                && matches!(step.kind, Kind::Known | Kind::Playable)
                && matches!(event, Some(Event::Discard { failed: false, .. }))
                && (self.state.is_playable(step.id) || self.state.is_basic_trash(step.id))
            {
                let ignore = Ignore {
                    turn: wc.turn,
                    order: step.order,
                    suit: wc.inference.suit_index,
                };
                if !self.ignores.contains(&ignore) {
                    self.pending_ignore.get_or_insert(ignore);
                }
            }
            if self.rules == Rules::Playful
                && (retained || !matches!(event, Some(Event::Play { .. })))
                || self.rules == Rules::Referential
                    && retained
                    && (self.state.deck[step.order]
                        .identity
                        .is_some_and(|id| self.state.stacks[id.suit_index as usize] + 1 < id.rank)
                        || matches!(step.kind, Kind::Known | Kind::Playable)
                            && !matches!(event, Some(Event::Discard { failed: false, .. }))
                        || step.kind == Kind::Prompt && matches!(event, Some(Event::Play { .. }))
                        || matches!(event, Some(Event::Discard { failed: true, order, .. }) if self.players[actor].thoughts[order].possible.contains(step.id)))
            {
                self.waiting.push(wc);
                continue;
            }
            if !wc.symmetric && self.rules == Rules::Referential {
                for s in wc
                    .path
                    .iter()
                    .filter(|s| matches!(s.kind, Kind::Finesse | Kind::Prompt))
                {
                    let c = &mut self.common.thoughts[s.order];
                    c.inferred = c.inferred.subtract(IdentitySet::singleton(s.id));
                    if c.inferred.is_empty() && self.superpositions & super::bit(s.order) == 0 {
                        c.inferred = s.old.intersect(c.possible);
                        c.finesse = None;
                    }
                }
            }
            let c = &mut self.common.thoughts[wc.focus];
            if c.possible.len() > 1 {
                c.inferred = c.inferred.subtract(IdentitySet::singleton(wc.inference));
            }
            if c.inferred.is_empty() && !c.reset {
                c.reset_inferences();
            }
        }
    }
}

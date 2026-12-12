// Ported from Will-Bot JS 1.12.0. SPDX-License-Identifier: GPL-3.0-only
use super::{connections::Connections, elimination::View, variant_policy};
use crate::model::{Clue, Event, Identity, IdentitySet, Observation, State};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thought {
    #[cfg(feature = "upstream-fixtures")]
    pub(crate) fixture_note: Option<crate::engine::fixture::MentalNote>,
    pub possible: IdentitySet,
    pub inferred: IdentitySet,
    pub chop_moved: bool,
    pub was_chop_moved: bool,
    pub finesse: Option<usize>,
    pub previous_finesse: Option<usize>,
    pub(crate) sieve_old_finesse: Option<(IdentitySet, bool)>,
    pub(super) finesse_index: Option<usize>,
    pub first_chop: bool,
    pub first_touch: Option<(usize, usize)>,
    pub focused: bool,
    pub reset: bool,
    pub known: bool,
    pub trash: bool,
    pub uncertain: bool,
    pub finesse_ids: IdentitySet,
    pub(super) connecting_turn: Option<usize>,
    pub rewind_face: Option<Identity>,
    pub(super) demonstrated: Option<Identity>,
    pub hidden: bool,
    pub gd: bool,
    pub called_to_play: bool,
    pub assume_playable: bool,
    pub certain_finessed: bool,
    pub info_lock: Option<IdentitySet>,
}

impl Thought {
    pub fn new(possible: IdentitySet) -> Self {
        Self {
            #[cfg(feature = "upstream-fixtures")]
            fixture_note: None,
            possible,
            inferred: possible,
            chop_moved: false,
            was_chop_moved: false,
            finesse: None,
            previous_finesse: None,
            sieve_old_finesse: None,
            finesse_index: None,
            first_chop: false,
            first_touch: None,
            focused: false,
            reset: false,
            known: false,
            trash: false,
            uncertain: false,
            finesse_ids: IdentitySet(0),
            connecting_turn: None,
            rewind_face: None,
            demonstrated: None,
            hidden: false,
            gd: false,
            called_to_play: false,
            assume_playable: false,
            certain_finessed: false,
            info_lock: None,
        }
    }
    pub fn possibilities(&self) -> IdentitySet {
        if self.inferred.is_empty() {
            self.possible
        } else {
            self.inferred
        }
    }
    pub fn touched(&self, clued: bool) -> bool {
        #[cfg(feature = "upstream-fixtures")]
        let clued = self.fixture_note.as_ref().map_or(clued, |f| f.touched || self.first_touch.is_some());

        clued || self.known || self.gd || self.called_to_play || self.finesse.is_some()
    }
    pub fn mark_chop_moved(&mut self) {
        self.chop_moved = true;
        self.previous_finesse = self.finesse.take();
        self.known = false;
        self.gd = false;
        self.called_to_play = false;
    }
    pub fn mark_finesse(&mut self, turn: usize) {
        self.finesse_index = Some(turn);
        self.previous_finesse = self.finesse.replace(turn);
    }
    pub fn reset_inferences(&mut self) {
        self.known = false;
        self.reset = true;
        let locked = self
            .info_lock
            .map(|set| set.intersect(self.possible))
            .filter(|set| !set.is_empty());
        if let (Some(_), Some((old, chop_moved))) = (self.finesse, self.sieve_old_finesse) {
            self.finesse = None;
            self.chop_moved = chop_moved;
            self.hidden = false;
            if locked.is_none() {
                self.info_lock = None;
            }
            self.inferred = self.info_lock.unwrap_or_else(|| old.intersect(self.possible));
            return;
        }
        self.inferred = locked.unwrap_or(self.possible);
        self.finesse = None;
        // An impossible information lock is discarded. Future clues may
        // narrow the restored possibilities independently in each seat.
        self.info_lock = match self.info_lock {
            Some(_) => locked,
            None => Some(self.inferred),
        };
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TeamUpdate {
    Draw,
    Literal,
    Interpretation,
}

#[derive(Clone)]
pub struct Game {
    pub state: State,
    pub thoughts: Vec<Thought>,
    pub level: u8,
    pub early_game: bool,
    pub last_clue_matches: bool,
    pub last_clue_fix: bool,
    pub last_distribution: bool,
    pub last_clue_save: bool,
    pub last_clue_stall: Option<u8>,
    pub stalled_five: bool,
    pub(super) no_stall_recurse: bool,
    pub(super) hypothetical: bool,
    pub(super) catchup: bool,
    pub discard_state: Option<super::discard::DiscardState>,
    pub dda: Option<Identity>,
    pub connections: Connections,
    pub common: View,
    pub(super) rewind_enabled: bool,
    pub(super) identifications: Vec<(usize, Identity)>,
    pub(super) demonstrations: Vec<(usize, Identity)>,
    pub(super) pending_demonstrations: Vec<(usize, Identity)>,
    pub(super) layers: super::rewind::Layers,
    pub(super) discard_rewind: Option<(usize, usize, Identity)>,
    pending_restores: u64,
    pending_uncertainty: u64,
    pub players: Vec<View>,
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
            early_game: obs
                .opening
                .as_ref()
                .and_then(|board| board.early_game)
                .unwrap_or(true),
            last_clue_matches: false,
            last_clue_fix: false,
            last_distribution: false,
            last_clue_save: false,
            last_clue_stall: None,
            stalled_five: false,
            no_stall_recurse: false,
            hypothetical: false,
            catchup: false,
            discard_state: None,
            dda: None,
            common: View::new(obs.variant, None),
            rewind_enabled: true,
            identifications: vec![],
            demonstrations: vec![],
            pending_demonstrations: vec![],
            layers: Default::default(),
            discard_rewind: None,
            pending_restores: 0,
            pending_uncertainty: 0,
            players: (0..obs.player_count)
                .map(|p| View::new(obs.variant, Some(p)))
                .collect(),
        };
        for event in &obs.events {
            game.apply(event)?;
        }
        Ok(game)
    }

    pub fn chop(&self, seat: usize) -> Option<usize> {
        self.state.hands[seat].iter().rev().copied().find(|&order| {
            let card = &self.thoughts[order];
            // A publicly known face can still have no convention status.
            // HGroup's chopIndex skips status-bearing cards only.
            !self.state.deck[order].clued && !card.chop_moved && !card.gd
                && !card.called_to_play && card.finesse.is_none()
        })
    }

    pub fn focus(&self, target: usize, list: &[usize], clue: Clue) -> Option<usize> {
        if let Some(pushed) = super::trash_push::focus(self, target, list, clue) {
            return Some(pushed);
        }
        self.chop(target)
            .filter(|o| list.contains(o))
            .or_else(|| variant_policy::positional(self, target, list, clue))
            .or_else(|| {
                (clue == Clue { kind: 1, value: 1 })
                    .then(|| {
                        super::chop_moves::ordered_ones_before_clue(self, list)
                            .first()
                            .copied()
                    })
                    .flatten()
            })
            .or_else(|| {
                let fresh = list
                    .iter()
                    .copied()
                    .filter(|&o| !self.state.deck[o].clued && !self.thoughts[o].known);
                if clue == (Clue { kind: 1, value: 5 })
                    && variant_policy::has_pink(self.state.variant)
                    && super::clues::severity(self, true) > 0
                {
                    fresh
                        .filter(|&o| {
                            !self.thoughts[o].chop_moved && !self.thoughts[o].touched(false)
                        })
                        .min()
                } else {
                    fresh.max()
                }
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

    pub fn common_possibilities(&self, order: usize) -> IdentitySet {
        self.common.thoughts[order].possibilities()
    }
    pub fn player_possibilities(&self, player: usize, order: usize) -> IdentitySet {
        self.players[player].thoughts[order].possibilities()
    }

    pub fn playable(&self, o: usize) -> bool {
        self.players[self.state.seat].playable(&self.state, o)
    }
    pub fn trash(&self, o: usize) -> bool {
        self.players[self.state.seat].trash(&self.state, o)
    }

    pub fn apply(&mut self, event: &Event) -> Result<(), String> {
        // A clue can revise an earlier connection before it reaches State::apply.
        if let Event::Clue {
            giver,
            target,
            clue,
            list,
        } = event
        {
            self.state.check_clue(*giver, *target, *clue, list)?;
        }
        if self.rewind_enabled {
            if let Some(rebuilt) = super::connections::rewind_if_refused(self, event)? {
                *self = rebuilt;
                return Ok(());
            }
        }
        if self.rewind_enabled
            && matches!(event, Event::Discard {order,..} if self.connections.contains_connector(*order))
        {
            let mut provisional = self.clone();
            provisional.apply_event(event)?;
            if let Some(revision) = provisional.discard_rewind {
                let mut ignored = self.connections.ignored().to_vec();
                ignored.push(revision);
                *self = super::rewind::rebuild_with_ignores(self, event, ignored)?;
                return Ok(());
            }
            if super::rewind::required(self, event).is_none() {
                *self = provisional;
                return Ok(());
            }
        }
        if let Some((order, id)) =
            super::rewind::required(self, event).filter(|_| self.rewind_enabled)
        {
            // Validate card ownership, legal event kind and reveal against the
            // unrevised history before using its identity to reinterpret it.
            self.state.clone().apply(event)?;
            *self = super::rewind::own_reveal(self, order, id, event)?;
            return Ok(());
        }
        self.apply_event(event)?;
        if self.rewind_enabled && self.layers.conflict.is_some() {
            super::rewind::resolve_layers(self, event)?;
        }
        if self.rewind_enabled && matches!(event, Event::Turn { .. }) {
            if let Some(rebuilt) = super::rewind::demonstrated(self)? {
                *self = rebuilt;
            }
        }
        Ok(())
    }

    pub(super) fn apply_event(&mut self, event: &Event) -> Result<(), String> {
        self.apply_event_mode(event, false)
    }

    pub(super) fn project_endgame_event(&mut self, event: &Event) -> Result<(), String> {
        self.apply_event_mode(event, true)
    }

    fn apply_event_mode(&mut self, event: &Event, endgame_search: bool) -> Result<(), String> {
        self.layers.conflict = None;
        // Focus is defined on the hand *before* this clue changes its chop.
        let focused = match event {
            Event::Clue {
                target, list, clue, ..
            } if *target < self.state.hands.len()
                && list.iter().all(|&o| o < self.thoughts.len()) =>
            {
                self.focus(*target, list, *clue).map(|o| {
                    (
                        o,
                        self.chop(*target).is_some_and(|chop| list.contains(&chop)),
                        self.state.deck[o].clued,
                    )
                })
            }
            _ => None,
        };
        let (chop_saves, positional, pink_fix_order) = match (event, focused) {
            (
                Event::Clue {
                    giver,
                    target,
                    clue,
                    list,
                },
                Some((focus, chop, _)),
            ) => {
                let saves = if chop && list.contains(&focus) {
                    variant_policy::chop_saves(self, *giver, *target, *clue, list, focus)
                } else {
                    IdentitySet(0)
                };
                let position =
                    !chop && variant_policy::positional(self, *target, list, *clue).is_some();
                let pink_fix_order = if variant_policy::has_pink(self.state.variant)
                    && clue.kind == 1
                    && clue.value != 1
                {
                    variant_policy::clued_ones(self, *target)
                        .into_iter()
                        .find(|o| list.contains(o))
                } else {
                    None
                };
                (saves, position, pink_fix_order)
            }
            _ => (IdentitySet(0), false, None),
        };
        super::connections::note_urgent_save(self, event, focused);
        let saved_before = match (event, focused) {
            (Event::Clue { giver, target, .. }, Some((o, _, old)))
                if *target == self.state.seat
                    && (!old || !self.common.thoughts[o].focused)
                    && self.common.thoughts[o].rewind_face.is_none() =>
            {
                self.players
                    .get(*giver)
                    .map(|view| view.saved_for_clue(&self.state, o))
            }
            _ => None,
        };
        let stall = super::clue_intent::Stall::before(self, event, focused);
        let cm = super::chop_moves::interpret(self, event, focused);
        let trash_clue = super::chop_moves::TrashClue::before(self, event, focused);
        let tempo = super::chop_moves::Tempo::before(self, event, focused, trash_clue.is_some());
        let prior_signal = self.discard_state;
        let discard = super::discard::Discard::before(self, event);
        if let Event::Play { player_index, order, .. } = event {
            if self.common.thoughts.get(*order).is_some_and(|card| card.finesse.is_some() || card.called_to_play) {
                if let Some(faces) = self.connections.finesses_while_finessed.get_mut(*player_index) {
                    *faces = IdentitySet(0);
                }
            }
        }
        let after_distribution = self.last_distribution
            && matches!(event, Event::Turn { .. })
            && matches!(self.state.history.last(), Some(Event::Clue { .. }));
        let pending_opening = self.state.defer_opening(event);
        if endgame_search {
            self.state.apply_search_event(event)?;
        } else if self.hypothetical {
            self.state.apply_hypothetical(event)?;
        } else {
            self.state.apply(event)?;
        }
        if matches!(
            event,
            Event::Play { .. } | Event::Discard { .. } | Event::Clue { .. }
        ) {
            self.dda = None;
            self.discard_state = None;
        }
        if let Event::Discard {
            order,
            failed: false,
            ..
        } = event
        {
            if !self.state.deck[*order].clued {
                self.early_game = false;
            }
        }
        let mut patches = match event {
            Event::Clue { target, .. } => self.state.hands[*target]
                .iter()
                .fold(0u64, |mask, &o| mask | (1 << o)),
            Event::Play { order, .. } | Event::Discard { order, .. } => 1 << order,
            _ => 0,
        };
        let old_common = self.common.thoughts.clone();
        if let Some((o, _, _)) = focused {
            // Link resolution during the literal clue already knows its focus.
            self.common.thoughts[o].focused = true;
        }
        if matches!(event, Event::Draw { .. }) {
            self.common.draw();
            for view in &mut self.players {
                view.draw();
            }
        }
        if let Event::Clue {
            target, list, clue, ..
        } = event
        {
            let touched = clue.possibilities(self.state.variant);
            for &o in &self.state.hands[*target] {
                let c = &mut self.common.thoughts[o];
                if list.contains(&o) && self.state.deck[o].clues.len() == 1 {
                    // A first literal clue replaces the previous play or
                    // discard status before H-Group interprets the clue.
                    let first = &self.state.deck[o].clues[0];
                    c.first_touch = Some((first.giver, first.turn));
                    c.finesse = None;
                    c.previous_finesse = None;
                    c.called_to_play = false;
                    c.gd = false;
                    c.was_chop_moved |= c.chop_moved;
                    c.chop_moved = false;
                }
                c.possible = c.possible.intersect(self.state.deck[o].possible);
                // onClue applies this clue to convention inferences separately.
                // An earlier restored inference can lie outside literal possibilities.
                c.inferred = if list.contains(&o) {
                    c.inferred.intersect(touched)
                } else {
                    c.inferred.subtract(touched)
                };
            }
        }
        if let Event::Play { order, .. } | Event::Discard { order, .. } = event {
            let c = &mut self.common.thoughts[*order];
            c.possible = self.state.deck[*order].possible;
            c.inferred = c.inferred.intersect(c.possible);
        }
        // A distribution clue returns after team elimination. Its next turn
        // applies good touch once, without refreshing the common links.
        if !after_distribution {
            self.common.card_elim(&self.state);
            self.common.good_touch(&self.state);
            self.common.refresh_links(&self.state);
        }
        // Interpretation operates on the common thought model. The observed
        // private beliefs are restored from the resulting team updates below.
        let update = if matches!(event, Event::Draw { .. }) {
            TeamUpdate::Draw
        } else {
            TeamUpdate::Literal
        };
        self.sync_views(&old_common, patches, update);
        // checkFix resets the common thoughts after the literal-clue team update.
        // Private views retain their own empty inference until a later public patch.
        let mut fix = false;
        let mut restored_on_clue = 0;
        let mut reset_connection = None;
        if let Event::Clue {
            target,
            giver,
            clue,
            list,
        } = event
        {
            for &o in &self.state.hands[*target] {
                let pink_reset = pink_fix_order.is_some()
                    && !old_common[o].focused
                    && list.contains(&o)
                    && self.common.hypo_stacks.contains(&0)
                    && self.state.deck[o]
                        .clues
                        .iter()
                        .rev()
                        .skip(1)
                        .all(|h| h.clue == (Clue { kind: 1, value: 1 }))
                    && self.state.deck[o].clues.len() > 1;
                if !old_common[o].inferred.is_empty() && self.common.thoughts[o].inferred.is_empty()
                    || pink_reset
                {
                    fix |= list.contains(&o) && self.state.deck[o].clues.len() > 1;
                    if *target == self.state.seat && !self.hypothetical {
                        self.layers.conflict = self.layers.conflict.or(old_common[o].finesse);
                    }
                    let old_id = old_common[o]
                        .possible
                        .only()
                        .or(old_common[o].rewind_face)
                        .or_else(|| old_common[o].info_lock.and_then(IdentitySet::only))
                        .or_else(|| old_common[o].inferred.only());
                    self.common.thoughts[o].reset_inferences();
                    if self.rewind_enabled
                        && !self.hypothetical
                        && self.common.thoughts[o].rewind_face.is_none()
                        && self.common.thoughts[o].demonstrated.is_none()
                        && self.connections.contains_connector(o)
                        && reset_connection.is_none()
                    {
                        reset_connection =
                            self.common.thoughts[o].possible.only().map(|id| (o, id));
                    }
                    if let Some(id) = old_id {
                        restored_on_clue |= self.common.restore_after_reset(o, id);
                    }
                }
            }
            // A fresh intersection that identifies an already touched
            // duplicate is a fix, even when it did not empty an inference.
            fix |= list.iter().copied().any(|o| {
                let t = &self.common.thoughts[o];
                let history = &self.state.deck[o].clues;
                old_common[o].possible != t.possible
                    && history.iter().filter(|h| h.clue == *clue).count() == 1
                    && self
                        .common
                        .identity(&self.state, o, false, false)
                        .is_some_and(|id| {
                            self.state.hands.iter().enumerate().any(|(seat, hand)| {
                                seat != *giver
                                    && hand.iter().copied().any(|other| {
                                        other != o
                                            && self.common.thoughts[other]
                                                .touched(self.state.deck[other].clued)
                                            && self.common.identity(&self.state, other, true, false)
                                                == Some(id)
                                    })
                            })
                        })
            });
        }
        if let Some((order, id)) = reset_connection {
            super::rewind::identify_for_clue_fix(self, order, id)?;
            fix = false;
        }
        patches = 0;
        if let (Event::Clue { giver, .. }, Some((focus, _, _))) = (event, focused) {
            let thought = &mut self.common.thoughts[focus];
            // interpret-clue restores an empty focus after literal Good Touch,
            // including previously reset cards touched by a late hard burn.
            if thought.inferred.is_empty() && old_common[focus].possible.len() > 1 {
                thought.inferred = thought.possible;
                patches |= 1 << focus;
            }
            self.connections
                .cancel_directly_clued_alternatives(&self.state, *giver, focus);
        }
        let literal_only = matches!(event, Event::Clue { .. })
            && (self.layers.mistake(self.state.turn) || self.level >= 3 && fix);
        // Fix clues return before the final team update. Their restored
        // inferences reach each private view on the following Turn.
        if literal_only {
            self.pending_restores |= restored_on_clue;
        } else {
            patches |= restored_on_clue;
        }
        if matches!(event, Event::Turn { .. }) {
            patches |= std::mem::take(&mut self.pending_restores);
        }
        let stall = if let Event::Clue { list, .. } = event {
            self.last_clue_matches = false;
            self.last_clue_fix = self.level >= 3 && fix;
            self.last_distribution = false;
            self.last_clue_save = false;
            self.last_clue_stall = None;
            stall
                .filter(|_| !literal_only)
                .and_then(|candidate| candidate.resolve(self, list, chop_saves))
        } else {
            None
        };
        let partial_stall = matches!(stall, Some(super::clue_intent::Result::Partial));
        let stall = stall.filter(|_| !partial_stall);
        let trash_clue = trash_clue.and_then(|candidate| candidate.resolve(self));
        let trash_move = trash_clue.is_some();
        let cm = trash_clue.or(cm);
        let mut before_interp = self.common.thoughts.clone();
        // A newly touched duplicate can already advance the projected stack.
        // The reference checks tempo on the literal clue before marking it trash.
        let trash_tempo = tempo.as_ref().filter(|_| !literal_only && stall.is_none() && trash_move).and_then(|tempo| {
                let disproved = self.connections.disproved_foci(&self.state);
                self.common.update_stacks(&self.state, &disproved);
                tempo.apply(self, partial_stall)
            });
        std::mem::swap(&mut self.thoughts, &mut self.common.thoughts);
        let distribution = match (event, focused) {
            (
                Event::Clue {
                    target, clue, list, ..
                },
                Some((focus, _, _)),
            ) if stall.is_none() => super::clues::distribution(self, *target, *clue, list, focus)
                .map(|ids| (focus, ids)),
            _ => None,
        };
        let pushed = match (event, focused) {
            (
                Event::Clue {
                    giver,
                    target,
                    clue,
                    list,
                },
                Some((o, _, _)),
            ) if !list.contains(&o) => Some((*giver, *target, o, *clue)),
            _ => None,
        };
        if let Some((_, _, focus, _)) = pushed {
            self.thoughts[focus].assume_playable = true;
        }
        if literal_only {
            if let Some((o, _, _)) = focused {
                self.thoughts[o].focused = old_common[o].focused;
            }
            if let (true, Event::Clue { clue, .. }, Some(order), Some((_, chop, _))) =
                (fix, event, pink_fix_order, focused)
            {
                let t = &mut self.thoughts[order];
                t.inferred = if chop && matches!(clue.value, 2 | 5) {
                    t.possible
                        .subtract(select(t.inferred, |id| self.state.is_playable(id)))
                } else {
                    select(t.inferred, |id| {
                        id.rank == clue.value && !self.state.is_playable(id)
                    })
                };
            }
            // Fixes and nested rewind mistakes preserve the literal clue.
            self.last_clue_matches = false;
        } else if let Some(result) = &stall {
            if let super::clue_intent::Result::Stall(index) = *result {
                self.last_clue_stall = Some(index);
                if let (Event::Clue { clue, .. }, Some((o, _, _))) = (event, focused) {
                    if clue.kind == 1 && variant_policy::has_pink(self.state.variant) {
                        self.thoughts[o].inferred =
                            select(self.thoughts[o].inferred, |id| id.rank == clue.value);
                    }
                }
                self.stalled_five |= index == 0 && self.early_game;
                self.last_clue_matches = true;
            }
        } else if let Some((giver, target, o, clue)) = pushed {
            super::trash_push::interpret(self, giver, target, o, clue, saved_before);
        } else if let Some((o, ids)) = distribution {
            self.thoughts[o].inferred = ids;
            self.thoughts[o].info_lock = Some(ids);
            self.thoughts[o].certain_finessed = true;
            self.thoughts[o].reset = false;
            self.last_clue_matches = true;
            self.last_distribution = true;
        } else if let Some(result) = trash_tempo {
            if self.level >= 6 && self.state.player_count() > 2 {
                self.last_clue_matches = result != super::chop_moves::TempoResult::NoChop;
                self.last_clue_stall = self.last_clue_matches.then_some(1);
            }
        } else if let Some(cm) = cm.filter(|m| m.valid_after(self)) {
            if focused.is_some() {
                self.last_clue_matches = true;
            }
            cm.apply(self);
        } else if let Some((o, rank, basic_trash)) =
            focused.and_then(|(o, _, _)| variant_policy::pink_trash_fix(self, event, o, positional))
        {
            let t = &mut self.thoughts[o];
            t.inferred = select(t.possible, |c| c.rank == rank);
            t.trash = basic_trash;
            self.last_clue_fix = true;
        } else if let (
            Event::Clue {
                giver,
                target,
                clue,
                list,
            },
            Some((o, chop, old)),
        ) = (event, focused)
        {
            let was_blind = old_common[o].finesse.is_some() && !old_common[o].trash;
            self.interpret(
                *giver,
                *target,
                *clue,
                list,
                o,
                chop,
                old,
                was_blind,
                saved_before,
                chop_saves,
                positional,
            );
            if *clue == (Clue { kind: 1, value: 1 }) && variant_policy::has_pink(self.state.variant)
            {
                variant_policy::assume_ones(self, *target);
            }
            if let Some(chop) =
                super::discard::resolve_generation(self, prior_signal, *giver, *target)
            {
                // Generation clears the common status directly. Each seat
                // retains its own prior interpretation of the discard.
                before_interp[chop].chop_moved = false;
            }
        }
        if let Some((o, _, _)) = focused.filter(|_| !literal_only) {
            self.thoughts[o].focused = true;
        }
        if matches!(event, Event::Turn { .. }) {
            self.connections.resolve_other_plays(&mut self.thoughts);
        }
        let implicit_resets = self.connections.release_retained_self(
            &self.state,
            &mut self.thoughts,
            event,
            self.catchup,
            self.last_clue_stall.is_some(),
        );
        self.interpret_anxiety(event);
        for (o, (before, after)) in before_interp.iter().zip(&self.thoughts).enumerate() {
            if before != after {
                patches |= 1 << o;
            }
        }
        // remove_finesse writes the focus inference as a team patch, then
        // resets the common card directly. Each seat retains its own lock
        // and can still reset privately if later copy elimination breaks it.
        for (order, previous) in before_interp.iter_mut().enumerate() {
            if implicit_resets & (1 << order) != 0 {
                previous.reset = self.thoughts[order].reset;
                previous.info_lock = self.thoughts[order].info_lock;
            }
        }
        std::mem::swap(&mut self.thoughts, &mut self.common.thoughts);
        // An ordinary discard has already eliminated and resolved links above.
        // Its convention reads those notes before any further elimination.
        let distribution_clue = self.last_distribution && matches!(event, Event::Clue { .. });
        if !matches!(event, Event::Discard { .. }) && !distribution_clue {
            self.common.good_touch(&self.state);
            if !after_distribution {
                self.common.refresh_links(&self.state);
            }
        }
        let restore = match event {
            Event::Discard {
                order,
                suit_index,
                rank,
                ..
            } if self.state.deck[*order].clued => {
                let id = Identity {
                    suit_index: *suit_index,
                    rank: *rank,
                };
                (!self.state.is_basic_trash(id)
                    && !self
                        .state
                        .hands
                        .iter()
                        .flatten()
                        .any(|&o| self.common.thoughts[o].possibilities().only() == Some(id)))
                .then_some(id)
            }
            _ => None,
        };
        if let Some(id) = restore {
            patches |= self.common.restore(id);
            // A sarcastic discard searches each hand after undoing its
            // private Good Touch elimination of the revealed identity.
            for view in &mut self.players {
                view.restore(id);
            }
        }
        let before_discard = self.common.thoughts.clone();
        if let Some(discard) = discard {
            self.discard_rewind = None;
            discard.apply(self, &mut patches);
        }
        let disproved = self.connections.disproved_foci(&self.state);
        self.common.update_stacks(&self.state, &disproved);
        if let Some(tempo) =
            tempo.filter(|_| !trash_move && self.level >= 6 && self.state.player_count() > 2
                && !literal_only && !positional && stall.is_none())
        {
            match tempo.apply(self, partial_stall) {
                Some(super::chop_moves::TempoResult::Stall) => self.last_clue_stall = Some(1),
                Some(super::chop_moves::TempoResult::NoChop) => self.last_clue_matches = false,
                _ => {}
            }
        }
        for (o, (before, after)) in before_discard.iter().zip(&self.common.thoughts).enumerate() {
            if before != after {
                patches |= 1 << o;
            }
        }
        // Interpreting an action runs team_elim again. Private copy-count
        // deductions can advance here even with no new public patch.
        if patches != 0
            || restore.is_some()
            || matches!(
                event,
                Event::Discard { .. } | Event::Play { .. } | Event::Clue { .. }
            )
        {
            self.sync_views(&before_interp, patches, TeamUpdate::Interpretation);
        }
        if matches!(
            event,
            Event::Play { .. } | Event::Clue { .. } | Event::Discard { .. }
        ) {
            self.pending_demonstrations = self.connections.demonstrated_on_play(&self.state, event);
        }
        // Clearing the acting player's uncertainty is the last operation in
        // interpret_play and interpret_discard. The pending common patch reaches
        // the private views on the next team elimination, after any draw.
        if matches!(event, Event::Play { player_index, .. } | Event::Discard { player_index, .. }
            if *player_index == self.state.seat)
        {
            for &order in &self.state.hands[self.state.seat] {
                if std::mem::take(&mut self.common.thoughts[order].uncertain) {
                    self.pending_uncertainty |= 1 << order;
                }
            }
        }
        let stomped_play = if let Event::Play { order, player_index, suit_index, rank } = *event {
            let face = Identity { suit_index, rank };
            let old = &old_common[order];
            let explicit_play = old.focused || (
                self.state.hands[player_index].iter().all(|&o| !self.common.playable(&self.state, o))
                && old.possible.iter().all(|id| id == face || self.state.is_basic_trash(id) || self.state.is_playable(id))
            );
            self.state.deck[order].clues.last().filter(|_| explicit_play).map(|c| c.turn)
        } else {
            None
        };
        let ambiguous_prompt =
            matches!(event, Event::Play { order, .. } if old_common[*order].possible.len() > 1);
        self.connections.update(
            &self.state,
            &mut self.thoughts,
            event,
            focused,
            &self.pending_demonstrations,
            ambiguous_prompt,
            stomped_play,
        );
        self.players[self.state.seat]
            .thoughts
            .clone_from(&self.thoughts);
        self.players[self.state.seat].update_stacks(&self.state, &disproved);
        if matches!(event, Event::Draw { .. })
            && self.state.deck.len() == self.state.hand_size * self.state.player_count()
        {
            self.state.install_deferred_opening(pending_opening)?;
            if let Some(notes) = self
                .state
                .opening
                .as_ref()
                .map(|board| board.pre_clues.clone())
            {
                super::endgame::prepare_notes(
                    &mut self.state,
                    &mut self.common,
                    &mut self.players,
                    &notes,
                )?;
                self.thoughts
                    .clone_from(&self.players[self.state.seat].thoughts);
            }
            #[cfg(feature = "upstream-fixtures")]
            {
                super::fixture::apply_views(&self.state, &mut self.common, &mut self.players)?;
                self.thoughts.clone_from(&self.players[self.state.seat].thoughts);
            }
        }
        Ok(())
    }

    /// Team elimination copies explicit public clue/interpretation patches.
    /// A deduction made by Good Touch in the common model is independent of
    /// deductions in the two-player observer's more limited private model.
    fn sync_views(
        &mut self,
        old_common: &[Thought],
        patches: u64,
        update: TeamUpdate,
    ) {
        let cleared = if update == TeamUpdate::Draw { 0 } else {
            std::mem::take(&mut self.pending_uncertainty)
        };
        let patches = patches | cleared;
        let disproved = self.connections.disproved_foci(&self.state);
        for view in &mut self.players {
            for (o, common) in self.common.thoughts.iter().enumerate() {
                if patches & (1 << o) == 0 {
                    continue;
                }
                let private = &mut view.thoughts[o];
                let possible = private.possible.intersect(common.possible);
                if let Some(old) = old_common.get(o) {
                    if old.previous_finesse != common.previous_finesse {
                        private.previous_finesse = common.previous_finesse;
                    }
                    if old.finesse_index != common.finesse_index {
                        private.finesse_index = common.finesse_index;
                    }
                    if old.finesse != common.finesse {
                        private.finesse = common.finesse;
                    }
                    if old.focused != common.focused {
                        private.focused = common.focused;
                    }
                    if old.certain_finessed != common.certain_finessed {
                        private.certain_finessed = common.certain_finessed;
                    }
                    if old.assume_playable != common.assume_playable {
                        private.assume_playable = common.assume_playable;
                    }
                    if old.uncertain != common.uncertain || cleared & (1 << o) != 0 {
                        private.uncertain = common.uncertain;
                    }
                    if old.finesse_ids != common.finesse_ids {
                        private.finesse_ids = common.finesse_ids;
                    }
                    if old.trash != common.trash {
                        private.trash = common.trash;
                    }
                    if old.known != common.known {
                        private.known = common.known;
                    }
                    if old.hidden != common.hidden {
                        private.hidden = common.hidden;
                    }
                    if old.gd != common.gd {
                        private.gd = common.gd;
                    }
                    if old.called_to_play != common.called_to_play {
                        private.called_to_play = common.called_to_play;
                    }
                    if old.chop_moved != common.chop_moved {
                        private.chop_moved = common.chop_moved;
                    }
                    if old.was_chop_moved != common.was_chop_moved {
                        private.was_chop_moved = common.was_chop_moved;
                    }
                    if old.first_touch != common.first_touch {
                        private.first_touch = common.first_touch;
                    }
                    if old.first_chop != common.first_chop {
                        private.first_chop = common.first_chop;
                    }
                    // Literal-clue patches contain the clue and its status.
                    // Copy elimination and link resets update each private
                    // view's lock and reset flag independently.
                    if update == TeamUpdate::Interpretation && old.info_lock != common.info_lock {
                        private.info_lock = common.info_lock;
                    }
                    if update == TeamUpdate::Interpretation && old.reset != common.reset {
                        private.reset = common.reset;
                    }
                }
                private.possible = possible;
                private.inferred = common.inferred.intersect(possible);
            }
            view.card_elim(&self.state);
            // onDraw only applies copy-count elimination and links in each
            // private hand. Good Touch is run on the next team update.
            if update != TeamUpdate::Draw {
                view.good_touch(&self.state);
            }
            view.refresh_links(&self.state);
            view.update_stacks(&self.state, &disproved);
        }
        self.thoughts
            .clone_from(&self.players[self.state.seat].thoughts);
    }

    fn interpret_anxiety(&mut self, event: &Event) {
        let seat = self.state.seat;
        if self.state.clue_tokens != 0
            || !matches!(event, Event::Turn { current_player_index, .. } if *current_player_index == seat)
        {
            return;
        }
        let player = &self.players[seat];
        let locked = self.state.hands[seat].iter().all(|&order| {
            let t = &player.thoughts[order];
            (t.touched(self.state.deck[order].clued) || t.chop_moved)
                && !player.playable(&self.state, order)
                && !player.trash(&self.state, order)
        });
        if !locked {
            return;
        }
        if let Some(order) = super::urgent::best_locked_play(self, seat) {
            let playable = select(player.thoughts[order].possible, |id| {
                self.state.is_playable(id)
            });
            if !playable.is_empty() {
                self.thoughts[order].inferred = self.thoughts[order].possible.intersect(playable);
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
        was_blind: bool,
        saved_before: Option<IdentitySet>,
        chop_saves: IdentitySet,
        positional: bool,
    ) {
        self.thoughts[o].first_chop |= chop && !old;
        let possible = variant_policy::focus_ids(
            self.state.variant,
            clue,
            positional,
            self.thoughts[o].possible,
        );
        let saves = possible.intersect(chop_saves);
        let mut direct = select(possible, |id| self.state.is_playable(id)).union(saves);
        if let Some(saved) = saved_before {
            direct = direct.subtract(saved);
        }
        let previous = self.thoughts[o].inferred;
        let face = self.state.deck[o].identity;
        // A giver cannot invoke find_own_finesses to recover a visible
        // identity excluded by the literal clue's Good Touch eliminations.
        // Trash finesses can explicitly restore a basic-trash identity.
        let excluded = giver == self.state.seat && face.is_some_and(|id| {
            !previous.contains(id) && !(self.level >= 14 && self.state.is_basic_trash(id))
        });
        let resolution = if excluded {
            super::focus::Resolution::Matched(IdentitySet(0))
        } else {
            super::focus::connected(
                self, giver, target, clue, list, o, chop, direct, saves, positional,
            )
        };
        direct = match resolution {
            super::focus::Resolution::Matched(ids) => ids,
            super::focus::Resolution::Conflicting(ids) => {
                self.thoughts[o].inferred = previous.intersect(ids);
                self.last_clue_matches = false;
                return;
            }
        };
        // A visible match in the existing inferences resolves this clue
        // inside that set; Good Touch exclusions from before the focus stand.
        // A visible focus can be explained by retrying its true identity after
        // Good Touch excluded it in favour of a still-finessed copy. Resolving
        // that clue intersects the old inference, even when it becomes empty.
        let eliminated_finesse = face.is_some_and(|id| {
            target != self.state.seat
                && !previous.contains(id)
                && direct.only() == Some(id)
                && self.state.hands.iter().flatten().copied().any(|other| {
                    other != o
                        && self.thoughts[other].finesse.is_some()
                        && self.thoughts[other].inferred.only() == Some(id)
                })
        });
        let mut matched = if eliminated_finesse
            || old
            || was_blind
            // resolve_clue preserves the inferred identities of a hidden
            // focus. Trash finesses explicitly restore their inferred trash.
            || face.is_none() && !self.thoughts[o].trash && !previous.intersect(direct).is_empty()
            || face.is_some_and(|id| previous.contains(id) && direct.contains(id))
        {
            direct.intersect(previous)
        } else {
            direct
        };
        if let Some(id) = matched.only() {
            if super::focus::colour_skips(self, giver, target, clue, list, o, id, positional)
                && !saves.contains(id)
            {
                matched = IdentitySet(0);
            }
        }
        // A direct clue to our previously bluffed card can resolve as a play
        // even when its interpretation contradicts every old bluff inference.
        // resolve_clue preserves that empty intersection in the shared notes.
        let contradicted_bluff = !self.hypothetical
            && target == self.state.seat
            && face.is_none()
            && was_blind
            && self.connections.is_bluff(o)
            && !direct.is_empty()
            && direct.intersect(previous).is_empty();
        self.last_clue_matches = eliminated_finesse
            || contradicted_bluff
            || face.is_none_or(|id| matched.contains(id)) && !matched.is_empty();
        if !self.last_clue_matches && !self.hypothetical {
            self.thoughts[o].reset = true;
            if target == self.state.seat
                && clue.kind == 1
                && !positional
                && variant_policy::has_pink(self.state.variant)
            {
                let t = &mut self.thoughts[o];
                let lock = t
                    .info_lock
                    .filter(|ids| !ids.is_empty())
                    .unwrap_or(t.possible)
                    .intersect(possible);
                t.info_lock = Some(lock);
                t.inferred = t.inferred.intersect(lock);
            }
        }
        if self.last_clue_matches {
            // H-Group resolves the whole set of plausible identities. A save
            // in that set wins even when the visible face is itself playable.
            self.last_clue_save = !matched.intersect(saves).is_empty();
            self.thoughts[o].inferred = matched;
            self.thoughts[o].info_lock = Some(matched);
        }
        // Good Touch runs independently after these public interpretation
        // changes; its private eliminations do not become team patches.
    }
}

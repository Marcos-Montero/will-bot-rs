// Ported from Will-Bot JS 1.12.0. SPDX-License-Identifier: GPL-3.0-only
use super::{connections::Connections, elimination::View};
use crate::model::{Clue, Event, Identity, IdentitySet, Observation, State};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thought {
    pub possible: IdentitySet,
    pub inferred: IdentitySet,
    pub chop_moved: bool,
    pub was_chop_moved: bool,
    pub finesse: Option<usize>,
    pub first_chop: bool,
    pub focused: bool,
    pub reset: bool,
    pub known: bool,
    pub uncertain: bool,
    pub finesse_ids: IdentitySet,
    pub(super) connecting_turn: Option<usize>,
    pub rewind_face: Option<Identity>,
    pub hidden: bool,
    pub gd: bool,
    pub called_to_play: bool,
    pub info_lock: Option<IdentitySet>,
}

impl Thought {
    pub fn new(possible: IdentitySet) -> Self {
        Self {
            possible,
            inferred: possible,
            chop_moved: false,
            was_chop_moved: false,
            finesse: None,
            first_chop: false,
            focused: false,
            reset: false,
            known: false,
            uncertain: false,
            finesse_ids: IdentitySet(0),
            connecting_turn: None,
            rewind_face: None,
            hidden: false,
            gd: false,
            called_to_play: false,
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
        clued || self.known || self.gd || self.called_to_play || self.finesse.is_some()
    }
    pub fn reset_inferences(&mut self) {
        self.known = false;
        self.reset = true;
        let locked = self
            .info_lock
            .map(|set| set.intersect(self.possible))
            .filter(|set| !set.is_empty());
        self.inferred = locked.unwrap_or(self.possible);
        self.finesse = None;
        self.info_lock = Some(self.inferred);
    }
}

#[derive(Clone)]
pub struct Game {
    pub state: State,
    pub thoughts: Vec<Thought>,
    pub level: u8,
    pub early_game: bool,
    pub last_clue_matches: bool,
    pub last_clue_stall: Option<u8>,
    pub stalled_five: bool,
    pub(super) no_stall_recurse: bool,
    pub(super) hypothetical: bool,
    pub discard_state: Option<super::discard::DiscardState>,
    pub dda: Option<Identity>,
    pub connections: Connections,
    pub common: View,
    pub(super) rewind_enabled: bool,
    pub(super) identifications: Vec<(usize, Identity)>,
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
            early_game: true,
            last_clue_matches: false,
            last_clue_stall: None,
            stalled_five: false,
            no_stall_recurse: false,
            hypothetical: false,
            discard_state: None,
            dda: None,
            common: View::new(obs.variant, None),
            rewind_enabled: true,
            identifications: vec![],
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
        self.state.hands[seat].iter().rev().copied().find(|&o| {
            !self.thoughts[o].touched(self.state.deck[o].clued) && !self.thoughts[o].chop_moved
        })
    }

    pub fn focus(&self, target: usize, list: &[usize], clue: Clue) -> Option<usize> {
        self.chop(target)
            .filter(|o| list.contains(o))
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
                list.iter()
                    .copied()
                    .filter(|&o| !self.state.deck[o].clued && !self.thoughts[o].known)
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
        if self.rewind_enabled {
            if let Some(rebuilt) = super::connections::rewind_if_refused(self, event)? {
                *self = rebuilt;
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
        self.apply_event(event)
    }

    pub(super) fn apply_event(&mut self, event: &Event) -> Result<(), String> {
        // Focus is defined on the hand *before* this clue changes its chop.
        let focused = match event {
            Event::Clue {
                target, list, clue, ..
            } if *target < self.state.hands.len()
                && list.iter().all(|&o| o < self.thoughts.len()) =>
            {
                self.focus(*target, list, *clue)
                    .map(|o| (o, self.chop(*target) == Some(o), self.state.deck[o].clued))
            }
            _ => None,
        };
        let saved_before = match (event, focused) {
            (Event::Clue { giver, target, .. }, Some((o, _, false)))
                if *target == self.state.seat && self.state.deck[o].identity.is_none() =>
            {
                self.players
                    .get(*giver)
                    .map(|view| view.saved_for_clue(&self.state, o))
            }
            _ => None,
        };
        let stall = super::clue_intent::Stall::before(self, event, focused);
        let cm = super::chop_moves::interpret(self, event, focused);
        let tempo = super::chop_moves::Tempo::before(self, event, focused);
        let discard = super::discard::Discard::before(self, event);
        self.state.apply(event)?;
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
        if matches!(event, Event::Draw { .. }) {
            self.common.draw();
            for view in &mut self.players {
                view.draw();
            }
        }
        if let Event::Clue { target, list, .. } = event {
            for &o in &self.state.hands[*target] {
                let c = &mut self.common.thoughts[o];
                if list.contains(&o) && c.chop_moved && self.state.deck[o].clues.len() == 1 {
                    c.chop_moved = false;
                    c.was_chop_moved = true;
                }
                c.possible = c.possible.intersect(self.state.deck[o].possible);
                c.inferred = c.inferred.intersect(c.possible);
                if c.inferred.is_empty() && !c.reset {
                    c.reset_inferences();
                }
            }
        }
        if let Event::Play { order, .. } | Event::Discard { order, .. } = event {
            let c = &mut self.common.thoughts[*order];
            c.possible = self.state.deck[*order].possible;
            c.inferred = c.inferred.intersect(c.possible);
        }
        self.common.card_elim(&self.state);
        self.common.good_touch(&self.state);
        self.common.refresh_links(&self.state);
        // Interpretation operates on the common thought model. The observed
        // private beliefs are restored from the resulting team updates below.
        self.sync_views(&old_common, patches, None);
        patches = 0;
        let stall = if let Event::Clue { list, .. } = event {
            self.last_clue_matches = false;
            self.last_clue_stall = None;
            stall.and_then(|candidate| candidate.resolve(self, list))
        } else {
            None
        };
        let before_interp = self.common.thoughts.clone();
        std::mem::swap(&mut self.thoughts, &mut self.common.thoughts);
        if let Some(result) = stall {
            if let super::clue_intent::Result::Stall(index) = result {
                self.last_clue_stall = Some(index);
                self.stalled_five |= index == 0 && self.early_game;
                self.last_clue_matches = true;
            }
        } else if let Some(cm) = cm {
            if focused.is_some() {
                self.last_clue_matches = true;
            }
            cm.apply(self);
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
            self.interpret(*giver, *target, *clue, list, o, chop, old, saved_before);
        }
        if let Some((o, _, _)) = focused {
            self.thoughts[o].focused = true;
        }
        self.connections
            .release_retained_self(&self.state, &mut self.thoughts, event);
        for (o, (before, after)) in before_interp.iter().zip(&self.thoughts).enumerate() {
            if before != after {
                patches |= 1 << o;
            }
        }
        std::mem::swap(&mut self.thoughts, &mut self.common.thoughts);
        self.common.good_touch(&self.state);
        self.common.refresh_links(&self.state);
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
            self.common.restore(id);
        }
        let before_discard = self.common.thoughts.clone();
        if matches!(event,Event::Play{player_index,..}|Event::Discard{player_index,..} if *player_index==self.state.seat)
        {
            for &o in &self.state.hands[self.state.seat] {
                self.common.thoughts[o].uncertain = false;
            }
        }
        if let Some(discard) = discard {
            discard.apply(self);
        }
        self.common.update_stacks(&self.state);
        if let Some(tempo) = tempo {
            tempo.apply(self);
        }
        for (o, (before, after)) in before_discard.iter().zip(&self.common.thoughts).enumerate() {
            if before != after {
                patches |= 1 << o;
            }
        }
        if patches != 0 || restore.is_some() {
            self.sync_views(&before_interp, patches, restore);
        }
        self.connections
            .update(&self.state, &mut self.thoughts, event, focused);
        self.players[self.state.seat]
            .thoughts
            .clone_from(&self.thoughts);
        self.players[self.state.seat].update_stacks(&self.state);
        Ok(())
    }

    /// Team elimination copies explicit public clue/interpretation patches.
    /// A deduction made by Good Touch in the common model is independent of
    /// deductions in the two-player observer's more limited private model.
    fn sync_views(&mut self, old_common: &[Thought], patches: u64, restore: Option<Identity>) {
        for view in &mut self.players {
            if let Some(id) = restore {
                view.restore(id);
            }
            for (o, common) in self.common.thoughts.iter().enumerate() {
                if patches & (1 << o) == 0 {
                    continue;
                }
                let private = &mut view.thoughts[o];
                let possible = private.possible.intersect(common.possible);
                if let Some(old) = old_common.get(o) {
                    if old.finesse != common.finesse {
                        private.finesse = common.finesse;
                    }
                    if old.focused != common.focused {
                        private.focused = common.focused;
                    }
                    if old.uncertain != common.uncertain {
                        private.uncertain = common.uncertain;
                    }
                    if old.finesse_ids != common.finesse_ids {
                        private.finesse_ids = common.finesse_ids;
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
                    if old.first_chop != common.first_chop {
                        private.first_chop = common.first_chop;
                    }
                    if old.info_lock != common.info_lock {
                        private.info_lock = common.info_lock;
                    }
                    if old.reset != common.reset {
                        private.reset = common.reset;
                    }
                }
                private.possible = possible;
                private.inferred = common.inferred.intersect(possible);
            }
            view.card_elim(&self.state);
            view.good_touch(&self.state);
            view.refresh_links(&self.state);
            view.update_stacks(&self.state);
        }
        self.thoughts
            .clone_from(&self.players[self.state.seat].thoughts);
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
        saved_before: Option<IdentitySet>,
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
        if !old {
            direct = super::focus::connected(self, giver, target, clue, list, o, chop, direct);
        }
        if let Some(saved) = saved_before {
            direct = direct.subtract(saved);
        }
        let face = self.state.deck[o].identity;
        self.last_clue_matches = face.is_none_or(|id| direct.contains(id))
            || (old && face.is_some_and(|id| self.thoughts[o].inferred.contains(id)));
        if !direct.is_empty() && !old {
            self.thoughts[o].inferred = direct;
            self.thoughts[o].info_lock = Some(direct);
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

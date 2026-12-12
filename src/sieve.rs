//! Playful Sieve and Referential Sieve, adapted from Will-Bot 1.12.0 (GPL-3.0).
mod actions;
mod clues;
mod connections;
mod policy;

use crate::engine::beliefs::Thought;
use crate::engine::elimination::View;
use crate::model::{Action, Event, Identity, IdentitySet, Observation, State};
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rules {
    Referential,
    Playful,
}

impl Rules {
    fn parse(name: &str) -> Result<Self, String> {
        match name {
            "RefSieve" => Ok(Self::Referential),
            "PlayfulSieve" => Ok(Self::Playful),
            _ => Err(format!("unknown Sieve convention {name}")),
        }
    }
}

pub(crate) fn solve_endgame(
    convention: &str,
    observation: &Observation,
    budget_ms: u64,
    monte_carlo: bool,
    pre_clues: &[crate::engine::endgame::PreClue],
) -> Result<Value, String> {
    if Rules::parse(convention)? != Rules::Referential {
        return Err("endgame search is supported for Referential Sieve".into());
    }
    let game = Game::replay(
        Rules::Referential,
        &crate::engine::endgame::with_notes(observation, pre_clues),
    )?;
    crate::engine::endgame::check_reference_arrangements(&game)?;
    crate::engine::endgame::solve_json(&game, budget_ms, monte_carlo)
}

#[derive(Clone)]
struct Game {
    rules: Rules,
    state: State,
    common: View,
    players: Vec<View>,
    discard_calls: u64,
    pending_notes: u64,
    superpositions: u64,
    permission: u64,
    shifts: Vec<usize>,
    public_faces_at_rewind: Vec<Option<Identity>>,
    // Playful initially freezes the observer's private Card and replaces it on
    // the first clue patch or elimination. Its shallowCopy retains that Card.
    frozen_draws: Vec<(usize, IdentitySet)>,
    playful_copy_depth: usize,
    last_was_lock: Vec<bool>,
    reasoning: Vec<usize>,
    waiting: Vec<connections::Waiting>,
    ignores: Vec<connections::Ignore>,
    pending_ignore: Option<connections::Ignore>,
    pending_identify: Option<(usize, Identity)>,
    last_move: &'static str,
}

const FROZEN_FACE: &str = "Cannot assign to read only property 'suitIndex' of object '#<Card>'";

fn bit(order: usize) -> u64 {
    1 << order
}

impl Game {
    fn replay(rules: Rules, obs: &Observation) -> Result<Self, String> {
        let board_notes = obs
            .opening
            .as_ref()
            .filter(|board| !board.pre_clues.is_empty() || !board.chop_moved.is_empty());
        if board_notes.is_some()
            && obs.events.len()
                < obs
                    .player_count
                    .checked_mul(obs.hand_size)
                    .ok_or("invalid deal")?
        {
            return Err("preClues requires the initial deal".into());
        }
        let mut game = Self {
            state: State::new(obs)?,
            common: View::new(obs.variant, None),
            players: (0..obs.player_count)
                .map(|p| View::new(obs.variant, Some(p)))
                .collect(),
            rules,
            discard_calls: 0,
            pending_notes: 0,
            superpositions: 0,
            permission: 0,
            shifts: vec![],
            frozen_draws: vec![],
            playful_copy_depth: 0,
            public_faces_at_rewind: vec![None; obs.variant.deck_size()],
            last_was_lock: vec![false; obs.player_count],
            reasoning: vec![],
            waiting: vec![],
            ignores: vec![],
            pending_ignore: None,
            pending_identify: None,
            last_move: "deal",
        };
        let mut blank = game.clone();
        let mut identified = vec![None; obs.variant.deck_size()];
        let mut rewinding = false;
        loop {
            let mut restart = false;
            for (i, e) in obs.events.iter().enumerate() {
                // handle_action first appends to history, before it reads the event.
                if game.rules == Rules::Playful {
                    game.check_copy_depth(1)?;
                }
                let reveal = match *e {
                    Event::Play {
                        player_index,
                        order,
                        suit_index,
                        rank,
                    } if player_index == obs.seat => {
                        Some((order, Identity { suit_index, rank }, true))
                    }
                    Event::Discard {
                        order,
                        suit_index,
                        rank,
                        failed,
                        ..
                    } if game.rules == Rules::Playful => {
                        Some((order, Identity { suit_index, rank }, failed))
                    }
                    _ => None,
                };
                if let Some((order, id, force)) = reveal {
                    if !(1..=5).contains(&id.rank)
                        || usize::from(id.suit_index) >= obs.variant.suits()
                    {
                        return Err(format!("event {i}: invalid revealed identity"));
                    }

                    if game.rules == Rules::Playful
                        && game
                            .state
                            .deck
                            .get(order)
                            .is_some_and(|c| c.identity.is_none())
                    {
                        game.check_copy_depth(2)?;
                    }
                    if game.writes_frozen_face(order) {
                        game.state
                            .clone()
                            .apply(e)
                            .map_err(|s| format!("event {i}: {s}"))?;
                        return Err(FROZEN_FACE.into());
                    }

                    if let Some(card) = game.common.thoughts.get(order) {
                        if identified.get(order) == Some(&None)
                            && (if matches!(e, Event::Play { .. }) {
                                card.inferred.only() != Some(id)
                            } else {
                                force
                                    || (card.possible.only().is_none()
                                        && !card.inferred.contains(id)
                                        && !game.revealed_trash(order, id))
                            })
                        {
                            // Check the original event before putting its now-public
                            // face in the reconstructed prefix.
                            game.state
                                .clone()
                                .apply(e)
                                .map_err(|s| format!("event {i}: {s}"))?;
                            if game.rules == Rules::Playful && matches!(e, Event::Discard { .. }) {
                                // interpret_discard applies onDiscard before testing for a rewind.
                                game.check_copy_depth(4)?;
                            }
                            identified[order] = Some(id);
                            blank.remember_reveals(&game);
                            game = blank.clone();
                            restart = true;
                            break;
                        }
                    }
                }
                if game.rules == Rules::Playful {
                    game.count_replay_copies(e)?;
                }
                game.apply(e).map_err(|s| format!("event {i}: {s}"))?;
                if let Some((order, id)) = game.pending_identify.take() {
                    if identified[order].is_none() {
                        identified[order] = Some(id);
                        blank.remember_reveals(&game);
                        game = blank.clone();
                        restart = true;
                        break;
                    }
                }
                if let Some(ignore) = game.pending_ignore.take() {
                    if !blank.ignores.contains(&ignore) {
                        blank.ignores.push(ignore);
                        blank.remember_reveals(&game);
                        game = blank.clone();
                        restart = true;
                        break;
                    }
                }
                let boundary = matches!(e, Event::Turn { .. })
                    || matches!(e, Event::Draw { .. })
                        && game.state.deck.len() == obs.player_count * obs.hand_size;
                if boundary {
                    if rewinding && matches!(e, Event::Draw { .. }) && obs.opening.is_some() {
                        // Test and recorded openings capture a post-deal rewind base.
                        game.playful_copy_depth = 0;
                    }
                    #[cfg(feature = "upstream-fixtures")]
                    if matches!(e, Event::Draw { .. }) {
                        crate::engine::fixture::apply_views(
                            &game.state,
                            &mut game.common,
                            &mut game.players,
                        )?;
                    }
                    let keys = game
                        .state
                        .hands
                        .iter()
                        .flatten()
                        .copied()
                        .filter(|&o| {
                            identified[o].is_some()
                                && game.state.deck[o].drawn_turn + 1 == game.state.turn
                        })
                        .collect::<Vec<_>>();
                    for order in keys {
                        let id = identified[order].unwrap();
                        if game.rules == Rules::Playful {
                            // identify appends history, rewrites an unknown private
                            // face, then team_elimP returns the last shallow copy.
                            let copies = 2 + usize::from(game.state.deck[order].owner == obs.seat);
                            game.check_copy_depth(copies)?;
                            game.playful_copy_depth += copies;
                        }
                        if game.writes_frozen_face(order) {
                            return Err(FROZEN_FACE.into());
                        }
                        game.state.identify_for_rewind(order, id)?;
                        game.common.thoughts[order].rewind_face = Some(id);
                        game.players[obs.seat].thoughts[order].rewind_face = Some(id);
                        game.sync_mask(bit(order), false);
                    }
                }
            }
            if !restart {
                return Ok(game);
            }
            rewinding = true;
        }
    }

    fn revealed_trash(&self, order: usize, id: Identity) -> bool {
        let me = &self.players[self.state.seat];
        self.state.is_basic_trash(id)
            || (!me
                .links
                .iter()
                .any(|link| link.orders.contains(&order) && link.identities.contains(id))
                && self.state.hands.iter().flatten().copied().any(|o| {
                    o != order
                        && self.saved(o)
                        && self.identity(me, o, false) == Some(id)
                        && self.state.deck[o].identity.is_none_or(|face| face == id)
                }))
    }

    fn check_copy_depth(&self, copies: usize) -> Result<(), String> {
        // Game.minimalCopy accepts source depth 100 and returns depth 101.
        if self.playful_copy_depth + copies > 101 {
            return Err("Maximum recursive depth reached.".into());
        }
        Ok(())
    }

    fn count_replay_copies(&mut self, event: &Event) -> Result<(), String> {
        // PlayfulSieve.shallowCopy delegates to Game.minimalCopy. The first
        // copy appends event history; temporary results from Basics.mutate
        // reach a greater depth than the game returned to the next event.
        let (retained, peak) = match *event {
            Event::Draw { order, .. } => {
                let copies = 2 + usize::from(
                    order.checked_add(1) == Some(self.state.hand_size * self.state.player_count()),
                );
                (copies, copies)
            }
            Event::Turn { .. } => (2, 2),
            Event::Clue { .. } => (2, 3),
            Event::Play {
                player_index,
                order,
                ..
            }
            | Event::Discard {
                player_index,
                order,
                ..
            } => {
                let rewrote = player_index == self.state.seat
                    && self.players[self.state.seat]
                        .thoughts
                        .get(order)
                        .is_some_and(|c| c.rewind_face.is_some());
                let retained = if rewrote { 2 } else { 3 };
                (retained, retained + 1)
            }
        };
        self.check_copy_depth(peak)?;
        self.playful_copy_depth += retained;
        Ok(())
    }

    fn writes_frozen_face(&self, order: usize) -> bool {
        self.frozen_draws.iter().any(|&(o, _)| o == order)
            && self.state.deck[order].identity.is_none()
    }

    fn remember_reveals(&mut self, game: &Game) {
        for event in &game.state.history {
            if let Event::Play {
                order,
                suit_index,
                rank,
                ..
            }
            | Event::Discard {
                order,
                suit_index,
                rank,
                ..
            } = *event
            {
                self.public_faces_at_rewind[order] = Some(Identity { suit_index, rank });
            }
        }
    }

    fn identity(&self, view: &View, o: usize, infer: bool) -> Option<Identity> {
        let c = &view.thoughts[o];
        c.possible
            .only()
            .or(c.rewind_face)
            .or_else(|| {
                if view.seat.is_some()
                    && view.seat != Some(self.state.deck[o].owner)
                    && view.hidden_faces & bit(o) == 0
                {
                    self.state.observed_face(o)
                } else {
                    None
                }
            })
            .or_else(|| {
                if infer {
                    c.info_lock
                        .and_then(IdentitySet::only)
                        .or(c.inferred.only())
                } else {
                    None
                }
            })
    }

    fn symmetric_playable(&self, view: &View, o: usize) -> bool {
        let c = &view.thoughts[o];
        let ids = c.possibilities();
        if self.rules == Rules::Referential && view.linked_orders & bit(o) != 0 {
            return false;
        }
        if c.trash && c.possible.iter().any(|id| self.state.is_basic_trash(id)) {
            return false;
        }
        if self.rules == Rules::Playful
            && view.linked_orders & bit(o) != 0
            && (self.state.strikes == 2
                || self.state.endgame_turns.is_some()
                || c.possible.iter().any(|i| {
                    !self.state.is_basic_trash(i)
                        && i.rank > self.state.stacks[i.suit_index as usize] + 1
                }))
        {
            return false;
        }
        ids.iter().any(|id| self.state.is_playable(id))
            && ids.iter().all(|id| {
                self.state.is_playable(id)
                    || self.rules == Rules::Playful && c.chop_moved && self.state.is_basic_trash(id)
            })
    }
    fn playable(&self, view: &View, order: usize) -> bool {
        let c = &view.thoughts[order];
        self.symmetric_playable(view, order)
            && (c.possible.len() == 1
                || self.state.deck[order]
                    .identity
                    .is_none_or(|i| c.inferred.contains(i)))
    }
    fn loaded(&self, view: &View, seat: usize) -> bool {
        self.state.hands[seat]
            .iter()
            .any(|&o| self.playable(view, o) || view.trash(&self.state, o))
    }
    fn touched(&self, order: usize) -> bool {
        self.common.thoughts[order].touched(self.state.deck[order].clued)
            && self.discard_calls & bit(order) == 0
    }
    fn saved(&self, order: usize) -> bool {
        self.touched(order) || self.common.thoughts[order].chop_moved
    }
    fn locked(&self, view: &View, seat: usize) -> bool {
        self.state.hands[seat].iter().all(|&o| self.saved(o)) && !self.loaded(view, seat)
    }
    fn called_discard(&self, seat: usize) -> bool {
        self.state.hands[seat]
            .iter()
            .any(|&o| self.discard_calls & bit(o) != 0)
    }
    fn playable_ids(&self) -> IdentitySet {
        IdentitySet::all(self.state.variant)
            .iter()
            .filter(|&i| self.state.is_playable(i))
            .collect()
    }
    fn call_play(&mut self, o: usize, ids: IdentitySet) {
        self.discard_calls &= !bit(o);
        let card = &mut self.common.thoughts[o];
        card.called_to_play = true;
        card.finesse = None;
        card.chop_moved = false;
        card.inferred = card.inferred.intersect(ids);
    }
    fn call_discard(&mut self, o: usize) {
        self.discard_calls |= bit(o);
        let card = &mut self.common.thoughts[o];
        card.called_to_play = false;
        card.finesse = None;
        card.chop_moved = false;
    }
    fn lock_hand(&mut self, seat: usize) {
        for &o in &self.state.hands[seat] {
            if !self.saved(o) && self.discard_calls & bit(o) == 0 {
                self.common.thoughts[o].mark_chop_moved();
            }
        }
        self.last_move = "lock";
    }
    fn sync(&mut self, previous: &[Thought], draw: bool) {
        let changed = self
            .common
            .thoughts
            .iter()
            .enumerate()
            .fold(0u64, |m, (o, c)| {
                if previous.get(o) != Some(c) {
                    m | bit(o)
                } else {
                    m
                }
            });
        self.sync_mask(changed, draw);
    }
    fn sync_mask(&mut self, changed: u64, draw: bool) {
        let changed = changed | std::mem::take(&mut self.pending_notes);
        self.common.sieve_good_touch(&self.state);
        self.common.refresh_links(&self.state);
        let disproved = self.disproved();
        self.common.update_stacks(&self.state, &disproved);
        for view in &mut self.players {
            for (o, card) in self.common.thoughts.iter().enumerate() {
                if draw || changed & bit(o) == 0 {
                    continue;
                }
                let private = &mut view.thoughts[o];
                let possible = private.possible.intersect(card.possible);
                let reset = private.reset;
                let info_lock = private.info_lock;
                *private = card.clone();
                // Literal and status patches do not transmit the local
                // inference-reset bookkeeping from common's elimination pass.
                private.reset = reset;
                private.info_lock = info_lock;
                private.possible = possible;
                private.inferred = card.inferred.intersect(possible);
            }
            view.card_elim(&self.state);
            if !draw {
                view.sieve_good_touch(&self.state);
            }
            view.refresh_links(&self.state);
            view.update_stacks(&self.state, &disproved);
        }
        if !self.frozen_draws.is_empty() {
            let view = &self.players[self.state.seat];
            self.frozen_draws.retain(|&(o, initial)| {
                (draw || changed & bit(o) == 0)
                    && self.state.hands[self.state.seat].contains(&o)
                    && view.thoughts[o] == Thought::new(initial)
            });
        }
    }

    fn apply(&mut self, event: &Event) -> Result<(), String> {
        self.apply_mode(event, false)
    }
    fn apply_mode(&mut self, event: &Event, projected: bool) -> Result<(), String> {
        let mut previous = self.common.thoughts.clone();
        let before = if matches!(
            event,
            Event::Clue { .. } | Event::Discard { .. } | Event::Play { .. }
        ) {
            Some(self.clone())
        } else {
            None
        };
        let opening = self.state.defer_opening(event);
        if projected {
            self.state.apply_search_event(event)?;
        } else {
            self.state.apply(event)?;
        }
        match *event {
            Event::Draw { order, .. } => {
                if let Some(id) = self.public_faces_at_rewind[order] {
                    if self.state.deck[order].identity.is_none() {
                        self.state.assign_for_search(order, id)?;
                    }
                }
                self.common.draw();
                for p in &mut self.players {
                    p.draw();
                }
                if self.rules == Rules::Playful && self.state.deck[order].owner == self.state.seat {
                    self.frozen_draws.push((
                        order,
                        self.players[self.state.seat].thoughts[order].possible,
                    ));
                }
                self.shifts.push(0);
                self.reasoning.push(0);
                self.common.card_elim(&self.state);
                self.sync(&previous, true);
                let has_board = opening.is_some();
                self.state.install_deferred_opening(opening)?;
                if has_board {
                    let board = self.state.opening.as_ref().unwrap();
                    let mut annotated = 0;
                    for pre in &board.pre_clues {
                        let t = &mut self.common.thoughts[pre.order];
                        t.possible = self.state.deck[pre.order].possible;
                        t.inferred = t.possible;
                        annotated |= bit(pre.order);
                    }
                    for &o in &board.chop_moved {
                        self.common.thoughts[o].mark_chop_moved();
                        annotated |= bit(o);
                    }
                    self.common.hypo_stacks.clone_from(&self.state.stacks);
                    for p in &mut self.players {
                        p.hypo_stacks.clone_from(&self.state.stacks);
                    }
                    self.common.card_elim(&self.state);
                    self.sync_mask(annotated, false);
                }
                return Ok(());
            }
            Event::Clue {
                giver,
                target,
                clue,
                ref list,
            } => {
                let old = before.as_ref().unwrap();
                let mask = clue.possibilities(self.state.variant);
                for &o in &self.state.hands[target] {
                    let c = &mut self.common.thoughts[o];
                    if list.contains(&o) {
                        if !old.state.deck[o].clued {
                            c.sieve_old_finesse = None;
                            c.finesse = None;
                            c.called_to_play = false;
                            c.chop_moved = false;
                            c.first_touch = Some((giver, self.state.turn));
                            self.discard_calls &= !bit(o);
                        }
                        c.inferred = c.inferred.intersect(mask);
                        if c.inferred != previous[o].inferred {
                            self.reasoning[o] = self.state.turn;
                        }
                    } else {
                        c.inferred = c.inferred.subtract(mask);
                    }
                    c.possible = c.possible.intersect(self.state.deck[o].possible);
                }
                self.common.card_elim(&self.state);
                let changed = self.state.hands[target]
                    .iter()
                    .fold(0u64, |m, &o| m | bit(o));
                self.sync_mask(changed, false);
                // onClue refreshes the private projections. Its common projection
                // still describes the position before this clue until interpretation.
                self.common.hypo_stacks.clone_from(&old.common.hypo_stacks);
                self.common.unknown_plays = old.common.unknown_plays;
                self.common.hypo_plays = old.common.hypo_plays;
                let mut fix = false;
                for &o in &self.state.hands[target] {
                    let before = &old.common.thoughts[o];
                    let pink_reset = self
                        .state
                        .variant
                        .special_suit()
                        .is_some_and(|(_, kind)| kind == crate::model::SuitKind::Pink)
                        && list.contains(&o)
                        && clue.kind == 1
                        && clue.value != 1
                        && !before.focused
                        && self.common.hypo_stacks.contains(&0)
                        && !old.state.deck[o].clues.is_empty()
                        && old.state.deck[o]
                            .clues
                            .iter()
                            .all(|r| r.clue.kind == 1 && r.clue.value == 1);
                    let dependent = self.connects_through(o);
                    let card = &mut self.common.thoughts[o];
                    if !before.inferred.is_empty() && card.inferred.is_empty() || pink_reset {
                        if dependent && card.rewind_face.is_none() {
                            if let Some(id) = card.possible.only() {
                                self.pending_identify.get_or_insert((o, id));
                            }
                        }
                        fix |= self.rules == Rules::Referential
                            || list.contains(&o) && old.state.deck[o].clued;
                        card.reset_inferences();
                        if let Some(id) = before
                            .possible
                            .only()
                            .or(before.rewind_face)
                            .or(before.inferred.only())
                        {
                            self.pending_notes |= self.common.restore_after_reset(o, id);
                        }
                    }
                }
                fix |= list.iter().any(|&o| {
                    let c = &self.common.thoughts[o];
                    if c.possible.len() == old.common.thoughts[o].possible.len()
                        || self.state.deck[o]
                            .clues
                            .iter()
                            .filter(|r| r.clue == clue)
                            .count()
                            > 1
                    {
                        return false;
                    }
                    self.identity(&self.common, o, false).is_some_and(|id| {
                        self.state.hands.iter().enumerate().any(|(p, h)| {
                            p != giver
                                && h.iter().copied().any(|q| {
                                    q != o
                                        && self.touched(q)
                                        && self.identity(&self.common, q, true) == Some(id)
                                })
                        })
                    })
                });
                if self.rules == Rules::Referential {
                    self.common.sieve_good_touch(&self.state);
                    self.common.refresh_links(&self.state);
                }
                previous = self.common.thoughts.clone();
                let before_notes = &previous;
                self.clue(old, giver, target, clue, list, fix)?;
                self.last_was_lock[giver] =
                    self.rules == Rules::Playful && self.last_move == "lock";
                if self.rules == Rules::Referential
                    && (&self.common.thoughts != before_notes
                        || matches!(self.last_move, "ref dc" | "ref play" | "reclue" | "lock"))
                {
                    // In 1.12.0 the top-level thoughts patch contains the complete
                    // common array. Subsequent private draws regain their visible faces.
                    for view in &mut self.players {
                        view.thoughts.clone_from(&self.common.thoughts);
                        view.hidden_faces |= (1u64 << self.state.deck.len()) - 1;
                    }
                    self.sync_mask(0, false);
                    return Ok(());
                }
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
                let id = Identity { suit_index, rank };
                let old = before.as_ref().unwrap();
                let card = &mut self.common.thoughts[order];
                card.possible = IdentitySet::singleton(id);
                card.inferred = card.inferred.intersect(card.possible);
                self.common.card_elim(&self.state);
                self.sync_mask(bit(order), false);
                previous = self.common.thoughts.clone();
                if self.rules == Rules::Referential
                    && matches!(event, Event::Discard { failed: false, .. })
                    && old.state.deck[order].clued
                    && !self.state.is_basic_trash(id)
                {
                    self.common = old.common.clone();
                    previous = self.common.thoughts.clone();
                }
                self.card_action(old, event, player_index, order, id);
                self.last_was_lock[player_index] = false;
                self.discard_calls &= !bit(order);
                self.permission &= !bit(order);
            }
            Event::Turn { .. } => self.update_connections(),
        }
        self.sync(&previous, false);
        Ok(())
    }
}

pub fn analyze(
    convention: &str,
    observation: &Observation,
    op: &str,
    budget_ms: u64,
) -> Result<Value, String> {
    let rules = Rules::parse(convention)?;
    let game = Game::replay(rules, observation)?;
    let held = || {
        game.state
            .deck
            .iter()
            .filter(|c| game.state.hands[c.owner].contains(&c.order))
    };
    let orders = |mask: u64| {
        held()
            .filter(|c| mask & bit(c.order) != 0)
            .map(|c| c.order)
            .collect::<Vec<_>>()
    };
    let beliefs_for = |view: &View| {
        held()
            .map(|c| {
                let t = &view.thoughts[c.order];
                json!({"order":c.order,"possible":t.possible.0,"inferred":t.inferred.0})
            })
            .collect::<Vec<_>>()
    };
    let beliefs = || beliefs_for(&game.players[observation.seat]);
    let status_for = |view: &View| {
        json!({
            "chopMoved":held().filter(|c|view.thoughts[c.order].chop_moved).map(|c|c.order).collect::<Vec<_>>(),
            "calledToDiscard":orders(game.discard_calls), "permissionToDiscard":orders(game.permission),
            "calledToPlay":held().filter(|c|view.thoughts[c.order].called_to_play).map(|c|c.order).collect::<Vec<_>>(),
            "finessed":held().filter(|c|view.thoughts[c.order].finesse.is_some()).map(|c|c.order).collect::<Vec<_>>()
        })
    };
    let status = || {
        let mut response = status_for(&game.common);
        response["lastMove"] = json!(game.last_move);
        response
    };
    match op {
        #[cfg(feature = "upstream-fixtures")]
        "inspect-fixture-hypo" => Ok(crate::engine::fixture::stacks(
            &game.common,
            &game.players[observation.seat],
        )),
        "inspect-sieve" => {
            let cards = |view: &View| {
                let mut notes = status_for(view);
                notes["beliefs"] = json!(beliefs_for(view));
                notes
            };
            let action = if game.state.legal_actions().is_empty() {
                None
            } else {
                Some(game.choose(budget_ms)?.0)
            };
            Ok(
                json!({"action":action,"common":cards(&game.common),"player":cards(&game.players[observation.seat])}),
            )
        }
        "inspect" => Ok(json!({"beliefs":beliefs()})),
        "inspect-conventions" => Ok(status()),
        "decide" | "analyze" | "candidates" => {
            if game.state.legal_actions().is_empty() {
                return Err("no active turn for the observing seat".into());
            }
            let (action, reason, choices) = game.choose(budget_ms)?;
            if op == "candidates" {
                return Ok(json!({"actions":choices}));
            }
            let mut answer = json!({"action":action,"reason":reason});
            if op == "analyze" {
                answer
                    .as_object_mut()
                    .unwrap()
                    .extend(status().as_object().unwrap().clone());
                answer["beliefs"] = json!(beliefs());
            }
            Ok(answer)
        }
        _ => Err(format!("unsupported {convention} operation {op}")),
    }
}

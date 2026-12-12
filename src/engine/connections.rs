//! Symmetric finesse connections on clues to the observing seat.
//! Adapted from Will-Bot's connecting-cards, update-wcs and update-turn.
use super::{
    beliefs::{Game, Thought},
    focus::{Kind, Step},
};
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

#[derive(Clone, Debug)]
struct Chain {
    last_advanced: Option<usize>,
    turn: usize,
    next_rank: u8,
    giver: usize,
    self_passback: bool,
    focus: usize,
    inference: Identity,
    symmetric: bool,
    steps: Vec<Step>,
    ambiguous_passback: bool,
    old_inferred: Vec<(usize, IdentitySet)>,
    old_chop_moves: u64,
}

impl Chain {
    fn directly_clued_step(&self, state: &State, giver: usize, face: Identity) -> Option<&Step> {
        if state.deck[self.focus].owner == giver {
            return None;
        }
        self.steps.iter().find(|step| {
            step.identities().only() == Some(face)
                && !(matches!(step.kind, Kind::Hidden(_) | Kind::HiddenPrompt)
                    && state.deck[step.order].owner == giver)
        })
    }

    fn newer_finesse_queued(&self, game: &Game) -> bool {
        let s = &game.state;
        self.steps.iter().any(|step| {
            matches!(step.kind, Kind::Finesse(_))
                && s.hands[s.deck[step.order].owner].iter().any(|&o| {
                    let t = &game.common.thoughts[o];
                    t.finesse > game.common.thoughts[step.order].finesse
                        && !t
                            .inferred
                            .iter()
                            .any(|id| id.suit_index == step.id.suit_index)
                })
        })
    }

    // JS getRealConnects indexes a rewind by non-hidden connectors already
    // played. A bluff's exposed face can belong to a different suit.
    fn impossible(&self, common: &[Thought]) -> bool {
        !common[self.focus].possible.contains(self.inference)
            || self.steps.iter().any(|step| {
                common[step.order].possible.intersect(step.identities()).is_empty()
            })
    }

    fn ignore_step(&self, index: usize) -> (usize, usize, Identity) {
        let rank = self.next_rank
            + self.steps[..index]
                .iter()
                .filter(|s| !matches!(s.kind, Kind::Hidden(_) | Kind::HiddenPrompt))
                .count() as u8;
        (
            self.turn,
            self.steps[index].order,
            Identity {
                rank,
                ..self.inference
            },
        )
    }
}

/// Skip clues focusing a card already expected to play on or before a pending
/// connection's focus in the same suit (get_clue_interp in clue-finder.js).
pub fn active_focus_blocks(game: &Game, giver: usize, focus: usize) -> bool {
    let Some(face) = game.state.deck[focus].identity else {
        return false;
    };
    game.connections.chains.iter().any(|chain| {
        face.suit_index == chain.inference.suit_index
            && face.rank <= chain.inference.rank
            && game.players[giver]
                .identity(&game.state, chain.focus, false, false)
                .is_none_or(|value| value == chain.inference)
    })
}

/// A newly saved chop can justify delaying an ordinary finesse at level five.
/// As in urgent_save(), every intervening seat including the giver must
/// already owe a playable finesse.
pub(super) fn note_urgent_save(game: &mut Game, event: &Event, focus: Option<(usize, bool, bool)>) {
    let (Event::Clue { giver, target, .. }, Some((order, true, false))) = (event, focus) else {
        return;
    };
    let s = &game.state;
    if game.level < 5
        || game.hypothetical
        || !game
            .connections
            .chains
            .iter()
            .any(|c| s.deck[c.steps[0].order].owner == *giver)
        || game.common.thoughts[order].chop_moved
        || game.common.thoughts[order].touched(s.deck[order].clued)
        || s.hands[*target].iter().any(|&o| game.common.trash(s, o))
        || super::signals::connectable_simple(game, s.next_player(*giver), *target, None)
    {
        return;
    }
    let mut stacks = s.stacks.clone();
    let mut played = IdentitySet(0);
    let mut seat = *giver;
    while seat != *target {
        let eligible = |o: usize| {
            let t = &game.common.thoughts[o];
            t.finesse.is_some()
                && t.inferred
                    .iter()
                    .all(|id| played.contains(id) || stacks[id.suit_index as usize] + 1 == id.rank)
        };
        let forced = s.hands[seat]
            .iter()
            .copied()
            .filter(|&o| eligible(o) && !game.common.thoughts[o].hidden)
            .min_by_key(|&o| game.common.thoughts[o].finesse);
        if forced.is_none_or(|o| o == 0) {
            return;
        }
        if let Some(id) = s.hands[seat]
            .iter()
            .copied()
            .filter(|&o| eligible(o))
            .min_by_key(|&o| game.common.thoughts[o].finesse)
            .and_then(|o| game.common.identity(s, o, true, true))
        {
            played = played.union(IdentitySet::singleton(id));
            stacks[id.suit_index as usize] += 1;
        }
        seat = s.next_player(seat);
    }
    if !super::clues::expects_clue(game, *target) {
        game.connections.important_turn = Some(s.turn);
    }
}

#[derive(Clone, Debug)]
struct SubstitutedPlay {
    order: usize,
    identity: Identity,
    old_inferred: IdentitySet,
    was_chop_moved: bool,
}

#[derive(Clone, Default, Debug)]
pub struct Connections {
    pub(super) intentional_discard: Option<usize>,
    /// Faces this giver has finessed while still owing a blind play.
    pub(super) finesses_while_finessed: [IdentitySet; 6],
    waiting: Vec<Waiting>,
    positional: Vec<(usize, Vec<(usize, IdentitySet)>)>,
    chains: Vec<Chain>,
    important_turn: Option<usize>,
    ignored: Vec<(usize, usize, Identity)>,
    identified: Vec<(usize, IdentitySet)>,
    bluffs: Vec<usize>,
    demonstrated_focus: Vec<(usize, IdentitySet)>,
    substituted: Vec<SubstitutedPlay>,
    stomped_plays: Vec<Chain>,
    played_alternatives: Vec<(usize, u64)>,
}

impl Connections {
    pub(super) fn record_positional(&mut self, turn: usize, steps: Vec<(usize, IdentitySet)>) {
        self.positional.push((turn, steps));
    }

    /// Reactors whose private hand could hide why an alternative clue works.
    /// The literal clue may already rule out a formerly available connection.
    pub(super) fn stall_reactors(&self, literal: &Game) -> u8 {
        self.chains
            .iter()
            .filter(|chain| {
                chain.turn == literal.state.turn
                    && chain.steps.iter().all(|step| {
                        !step
                            .identities()
                            .intersect(literal.common.thoughts[step.order].possible)
                            .is_empty()
                    })
            })
            .flat_map(|chain| &chain.steps)
            .filter(|step| !matches!(step.kind, Kind::Known))
            .fold(0, |seats, step| {
                seats | (1 << literal.state.deck[step.order].owner)
            })
    }

    pub(super) fn note_important(&mut self, state: &State, focus: usize, steps: &[Step]) {
        if state.level >= 5 {
            let giver = state.current_player;
            let target = state.deck[focus].owner;
            let mut seat = state.next_player(giver);
            while seat != giver {
                if steps.iter().any(|s| {
                    state.deck[s.order].owner == seat
                        && matches!(s.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_))
                }) {
                    self.important_turn = Some(state.turn);
                    break;
                }
                if seat != target
                    && !steps.iter().any(|s| {
                        state.deck[s.order].owner == seat && !matches!(s.kind, Kind::Known)
                    })
                {
                    break;
                }
                seat = state.next_player(seat);
            }
        }
    }

    pub(super) fn record(
        &mut self,
        state: &State,
        focus: usize,
        inference: Identity,
        symmetric: bool,
        steps: &[Step],
        before: &[Thought],
    ) {
        // A bystander can supply an already playable card whose colour is
        // still ambiguous to them. The receiver's symmetric route through it
        // remains a waiting connection even when no prompt or finesse is needed.
        let observer_play = symmetric
            && state.current_player != state.seat
            && state.deck[focus].owner != state.seat
            && steps.iter().any(|step| {
                matches!(step.kind, Kind::Playable(_))
                    && state.deck[step.order].owner == state.seat
            });
        if (observer_play || steps.iter().any(|step| {
            matches!(
                step.kind,
                Kind::Finesse(_)
                    | Kind::Bluff(_)
                    | Kind::Hidden(_)
                    | Kind::Prompt
                    | Kind::HiddenPrompt
            )
        })) && !self.chains.iter().any(|chain| {
            chain.focus == focus
                && chain.inference == inference
                && chain
                    .steps
                    .iter()
                    .map(|s| s.order)
                    .eq(steps.iter().map(|s| s.order))
        }) {
            if !symmetric {
                self.note_important(state, focus, steps);
            }
            self.chains.push(Chain {
                last_advanced: None,
                turn: state.turn,
                ambiguous_passback: false,
                next_rank: state.stacks[inference.suit_index as usize] + 1,
                giver: state.current_player,
                self_passback: false,
                focus,
                inference,
                symmetric,
                steps: steps.to_vec(),
                old_chop_moves: steps
                    .iter()
                    .filter(|s| before[s.order].chop_moved)
                    .fold(0, |mask, s| mask | (1 << s.order)),
                old_inferred: steps
                    .iter()
                    .map(|s| (s.order, before[s.order].inferred))
                    .collect(),
            });
        }
    }

    /// Reinterpret a physical connection if a later clue focuses its exact
    /// identity instead. The player waiting for their own focus may still give
    /// a clue, and a hidden connector cannot see their own card.
    pub(super) fn clue_revision(
        &self,
        game: &Game,
        event: &Event,
    ) -> Option<(usize, usize, Identity)> {
        let Event::Clue {
            giver,
            target,
            list,
            clue,
        } = event
        else {
            return None;
        };
        let s = &game.state;
        let focus = game.focus(*target, list, *clue)?;
        let face = s.deck[focus].identity?;
        self.chains
            .iter()
            .filter(|c| !c.symmetric)
            .find_map(|chain| {
                let step = chain.directly_clued_step(s, *giver, face)?;
                let entry = (chain.turn, step.order, step.id);
                (!self.ignored.contains(&entry)).then_some(entry)
            })
    }

    pub(super) fn cancel_directly_clued_alternatives(
        &mut self,
        state: &State,
        giver: usize,
        focus: usize,
    ) {
        if let Some(face) = state.deck[focus].identity {
            self.chains.retain(|chain| {
                !chain.symmetric || chain.directly_clued_step(state, giver, face).is_none()
            });
        }
    }

    /// If this literal clue rules out our waiting connection and also
    /// identifies the conflicting slot in our hand, reinterpret its draw.
    pub(super) fn identify_from_clue(
        &self,
        game: &Game,
        target: usize,
        clue: Clue,
        list: &[usize],
    ) -> Option<(usize, Identity)> {
        let state = &game.state;
        if target != state.seat {
            return None;
        }
        let touched_ids = clue.possibilities(state.variant);
        let possible = |order: usize| {
            let previous = game.common.thoughts[order].possible;
            if state.deck[order].owner != target {
                previous
            } else if list.contains(&order) {
                previous.intersect(touched_ids)
            } else {
                previous.subtract(touched_ids)
            }
        };
        self.chains
            .iter()
            .filter(|chain| state.deck[chain.focus].owner == target)
            .find_map(|chain| {
                // The first impossible connector takes precedence over its focus.
                let order = chain
                    .steps
                    .iter()
                    .find(|step| possible(step.order).intersect(step.identities()).is_empty())
                    .map(|step| step.order)
                    .or_else(|| {
                        (!possible(chain.focus).contains(chain.inference)).then_some(chain.focus)
                    })?;
                let held = state.hands[target].contains(&order);
                (held && game.common.thoughts[order].rewind_face.is_none())
                    .then(|| possible(order).only().map(|id| (order, id)))
                    .flatten()
            })
    }

    pub(super) fn identified(&self) -> &[(usize, IdentitySet)] {
        &self.identified
    }

    pub(super) fn ignored(&self) -> &[(usize, usize, Identity)] {
        &self.ignored
    }

    pub(super) fn set_ignored(&mut self, ignored: Vec<(usize, usize, Identity)>) {
        self.ignored = ignored;
    }

    pub(super) fn ignored_orders(&self, turn: usize, needed: Identity) -> u64 {
        self.ignored
            .iter()
            .filter(|(t, _, id)| *t == turn && *id == needed)
            .fold(0, |mask, (_, o, _)| mask | (1 << o))
    }

    pub(super) fn ignored_first_slots(&self, state: &State) -> u64 {
        // A first blind play may be a bluff in a different suit. A refusal
        // excludes its order at this connection index across all suits.
        self.ignored
            .iter()
            .filter(|(turn, _, id)| {
                *turn == state.turn && id.rank == state.stacks[usize::from(id.suit_index)] + 1
            })
            .fold(0, |mask, (_, order, _)| mask | (1 << order))
    }

    pub fn rejects_clue(
        &self,
        before: &Game,
        after: &Game,
        giver: usize,
        target: usize,
        list: &[usize],
    ) -> bool {
        let stomped = self.chains.iter().any(|chain| {
            before.players[giver]
                .identity(&before.state, chain.focus, false, false)
                .is_none_or(|id| id == chain.inference)
                && chain.steps.iter().any(|step| {
                    list.contains(&step.order)
                        && after.common.thoughts[step.order]
                            .inferred
                            .iter()
                            .all(|id| after.state.is_playable(id))
                })
        });
        let unsaved = after.state.hands[target].iter().copied().filter(|&order| {
            let card = &after.common.thoughts[order];
            !card.chop_moved && !card.touched(after.state.deck[order].clued)
        });
        let mut unsaved = unsaved.peekable();
        let fake_lock = unsaved.peek().is_some()
            && unsaved.all(|order| {
                after.connections.chains.iter().any(|chain| {
                    after.state.deck[chain.focus].owner == target
                        && chain.steps.iter().any(|step| {
                            step.order == order
                                && step
                                    .identities()
                                    .iter()
                                    .any(|id| !after.state.is_playable(id))
                        })
                })
            })
            && !super::play_order::loaded(after, target);
        stomped
            || fake_lock
            || self.chains.iter().any(|chain| {
                chain.symmetric
                    && chain.steps.iter().any(|s| {
                        s.order != 0
                            && matches!(s.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_))
                            && before.common.thoughts[s.order].finesse.is_none()
                            && after.common.thoughts[s.order].finesse.is_some()
                    })
            })
    }

    pub fn can_clue_while_finessed(&self, game: &Game) -> bool {
        let s = &game.state;
        let mut cards = 0;
        for chain in &self.chains {
            if chain.symmetric || s.deck[chain.steps[0].order].owner != s.seat {
                continue;
            }
            cards += chain.steps.len();
            if cards >= 3 {
                return false;
            }
            if let Some(next) = chain.steps.get(1) {
                let owner = s.deck[next.order].owner;
                let target = s.deck[chain.focus].owner;
                let offset = |p: usize| (p + s.player_count() - s.seat) % s.player_count();
                let end = offset(target);
                if owner == s.seat || offset(owner) > end {
                    return false;
                }
            }
        }
        true
    }

    pub(super) fn requires_finesse_play(&self, order: usize) -> bool {
        self.chains.iter().any(|chain| {
            !chain.symmetric
                && chain.steps.iter().any(|s| s.order == order)
                && chain
                    .steps
                    .iter()
                    .any(|s| matches!(s.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_)))
        })
    }

    pub(super) fn symmetric_dependency(&self, order: usize) -> bool {
        self.chains
            .iter()
            .any(|c| c.symmetric && c.steps.iter().any(|step| step.order == order))
    }

    pub(super) fn pending_dependency(&self, order: usize) -> bool {
        self.chains
            .iter()
            .any(|c| c.steps.iter().any(|step| step.order == order))
    }

    pub(super) fn disproved_foci(&self, state: &State) -> Vec<(usize, Identity)> {
        self.chains
            .iter()
            .filter_map(|chain| {
                let face = state.deck[chain.focus].identity?;
                (face != chain.inference).then_some((chain.focus, chain.inference))
            })
            .collect()
    }

    pub(super) fn revealed_focus(&self, order: usize) -> Option<Identity> {
        self.chains
            .iter()
            .find(|c| !c.symmetric && c.focus == order)
            .map(|c| c.inference)
    }

    pub(super) fn proving_finesse(&self, game: &Game, seat: usize) -> bool {
        let state = &game.state;
        self.chains.iter().any(|chain| state.deck[chain.focus].owner == state.seat
            && chain.steps.iter().any(|step| {
                state.deck[step.order].owner == seat && game.thoughts[step.order].uncertain
                    && matches!(step.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_))
            }))
    }

    pub(super) fn unverified_connection(&self, state: &State, order: usize) -> bool {
        self.chains.iter().any(|chain| {
            state.deck[chain.focus].owner == state.seat
                && chain
                    .steps
                    .iter()
                    .position(|step| step.order == order)
                    .is_some_and(|i| {
                        chain.steps[..=i]
                            .iter()
                            .any(|step| !matches!(step.kind, Kind::Known | Kind::Playable(_)))
                    })
        })
    }

    pub(super) fn waiting_on_focus(&self, order: usize) -> bool {
        self.chains.iter().any(|chain| chain.focus == order)
    }

    pub(super) fn conflicts_with_play(
        &self,
        s: &State,
        player: usize,
        order: usize,
        possible: IdentitySet,
    ) -> bool {
        let mut dependent = false;
        let mut replaceable = true;
        for chain in self
            .chains
            .iter()
            .filter(|c| player != s.seat || !c.symmetric)
        {
            if chain.focus == order
                && !s.is_playable(chain.inference)
                && possible.contains(chain.inference)
            {
                return true;
            }
            if let Some(step) = chain.steps.iter().find(|step| step.order == order) {
                if !s.is_playable(step.id) && possible.contains(step.id) {
                    return true;
                }
                dependent = true;
                replaceable &= self.chains.iter().any(|other| {
                    other.focus == chain.focus
                        && !other.steps.iter().any(|step| step.order == order)
                });
            }
        }
        dependent && replaceable
    }

    pub fn hidden_at_risk(&self, game: &Game, best: usize) -> bool {
        let state = &game.state;
        let next = state.next_player(state.seat);
        let last = state.hands[next].iter().rev().copied().find(|&o| {
            let thought = &game.common.thoughts[o];
            thought.finesse.is_some()
                || !thought.touched(state.deck[o].clued) && !thought.chop_moved
        });
        self.chains.iter().any(|chain| {
            !chain.symmetric
                && chain.steps.iter().any(|s| s.order == best)
                && chain.steps.iter().enumerate().any(|(i, s)| {
                    matches!(s.kind, Kind::Hidden(_))
                        && state.deck[s.order].owner == next
                        && chain.steps[i + 1..]
                            .iter()
                            .any(|later| Some(later.order) == last)
                })
        })
    }

    pub(super) fn resolve_other_plays(&mut self, thoughts: &mut [Thought]) {
        Self::remove_finesses(thoughts, &std::mem::take(&mut self.stomped_plays));
        for replacement in self.substituted.drain(..) {
            let t = &mut thoughts[replacement.order];
            let rest = t
                .inferred
                .subtract(IdentitySet::singleton(replacement.identity));
            if rest.is_empty() {
                t.inferred = replacement.old_inferred.intersect(t.possible);
                t.finesse = t.previous_finesse.take();
                t.chop_moved |= replacement.was_chop_moved;
                t.hidden = false;
            } else {
                t.inferred = rest;
            }
        }
    }

    fn advance_chains(
        &mut self,
        state: &State,
        thoughts: &[Thought],
        event: &Event,
        ambiguous_prompt: bool,
        stomped_play: Option<usize>,
    ) {
        if let Event::Play {
            order,
            suit_index,
            rank,
            ..
        } = *event
        {
            let face = Identity { suit_index, rank };
            self.played_alternatives.clear();
            for chain in &self.chains {
                let step = chain.steps[0];
                if step.order == order && step.accepts(face) {
                    // JS resolves every waiting connection from the same
                    // list on the following turn. Preserve the alternatives
                    // this play completes before advancing the Rust chains.
                    let orders = chain
                        .old_inferred
                        .iter()
                        .fold(0u64, |set, (order, _)| set | (1 << order));
                    self.played_alternatives.push((chain.focus, orders));
                }
                let confirms =
                    matches!(step.kind, Kind::Bluff(_) | Kind::Finesse(_) | Kind::Hidden(_))
                        && !state.deck[order].clued
                        || state.level < 5 && matches!(step.kind, Kind::Prompt) && ambiguous_prompt;
                if confirms && step.order == order && step.accepts(face) {
                    let ids = IdentitySet::singleton(chain.inference);
                    if let Some((_, set)) = self
                        .demonstrated_focus
                        .iter_mut()
                        .find(|(o, _)| *o == chain.focus)
                    {
                        *set = set.union(ids);
                    } else {
                        self.demonstrated_focus.push((chain.focus, ids));
                    }
                }
            }
        }
        let real_connectors = self
            .chains
            .iter()
            .filter(|chain| !chain.symmetric)
            .fold(0u64, |orders, chain| orders | (1 << chain.steps[0].order));
        self.chains.retain_mut(|chain| {
            let step = chain.steps[0];
            let reacts = state.deck[step.order].owner;
            match event {
                Event::Play {
                    order,
                    player_index,
                    suit_index,
                    rank,
                } => {
                    let face = Identity {
                        suit_index: *suit_index,
                        rank: *rank,
                    };
                    if *order == chain.focus && chain.inference != face
                        || *order == step.order && !step.accepts(face)
                    {
                        return false;
                    }
                    let t = &thoughts[step.order];
                    let identified = t
                        .possible
                        .only()
                        .or(t.rewind_face)
                        .or(t.demonstrated)
                        .or(state.deck[step.order].identity)
                        .or_else(|| t.info_lock.and_then(IdentitySet::only))
                        .or_else(|| t.inferred.only());
                    let other_play = *player_index != reacts
                        && step.accepts(face)
                        && identified == Some(face)
                        && !matches!(step.kind, Kind::Hidden(_) | Kind::HiddenPrompt);
                    // Each simultaneous reading removes its expected identity.
                    // A purely symmetric route never wrote a finesse note.
                    if other_play && t.finesse.is_some() && real_connectors & (1 << step.order) != 0
                    {
                        self.substituted.push(SubstitutedPlay {
                            order: step.order,
                            identity: face,
                            old_inferred: chain
                                .old_inferred
                                .iter()
                                .find(|(o, _)| *o == step.order)
                                .map_or(t.possible, |(_, old)| *old),
                            was_chop_moved: chain.old_chop_moves & (1 << step.order) != 0,
                        });
                    }
                    if *order == step.order && matches!(step.kind, Kind::Finesse(_) | Kind::Hidden(_))
                        && stomped_play.is_some_and(|turn| turn > chain.turn)
                        && chain.steps.get(1).is_some_and(|next| {
                            let owner = state.deck[next.order].owner;
                            matches!(next.kind, Kind::Prompt | Kind::Finesse(_) | Kind::Hidden(_) | Kind::HiddenPrompt)
                                && (owner == state.seat && thoughts[next.order].rewind_face.is_none()
                                    || chain.symmetric && owner == state.deck[chain.focus].owner
                                        && state.deck[next.order].identity != Some(next.id))
                        }) {
                        self.stomped_plays.push(chain.clone());
                        return false;
                    }
                    if *order == step.order || other_play {
                        if !matches!(step.kind, Kind::Hidden(_) | Kind::HiddenPrompt) {
                            chain.next_rank += 1;
                        }
                        if *order == step.order { chain.last_advanced = Some(state.turn); }
                        chain.steps.remove(0);
                        chain
                            .steps
                            .retain(|s| state.hands[state.deck[s.order].owner].contains(&s.order));
                        // Demonstrating the focus releases its waiting connection
                        // once only clued continuations or a self-finesse remain.
                        if *order == step.order
                            && !state.deck[*order].clued
                            && matches!(step.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_))
                            && chain.steps.iter().all(|later| {
                                !matches!(
                                    later.kind,
                                    Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_)
                                ) || state.deck[later.order].owner == state.deck[chain.focus].owner
                            })
                        {
                            return false;
                        }
                        return !chain.steps.is_empty();
                    }
                }
                // Revealing the focus disproves other readings at the start of
                // the next turn. Keep them until that update restores the notes
                // on their connecting cards, including reverse trash finesses.
                Event::Discard { order, .. }
                    if chain.steps.iter().any(|s| s.order == *order) =>
                {
                    return false;
                }
                _ => {}
            }
            true
        });
    }

    /// A receiver may wait one turn if another intervening hand can
    /// supply an identity promised by a different reading of the same clue.
    fn allows_hesitation(&self, state: &State, common: &[Thought], chain: &Chain) -> bool {
        let reacting = state.deck[chain.steps[0].order].owner;
        if chain.self_passback
            || matches!(chain.steps[0].kind, Kind::Bluff(_))
            || reacting != state.seat && reacting != state.deck[chain.focus].owner
        {
            return false;
        }
        let order = chain.steps[0].order;
        let alternatives: IdentitySet = self
            .chains
            .iter()
            .filter(|other| other.focus == chain.focus && !std::ptr::eq(chain, *other))
            .flat_map(|other| {
                other
                    .steps
                    .iter()
                    // Competing readings can ask the receiver to supply a
                    // later rank from a different, unseen slot of their own.
                    .filter(|step| {
                        step.order == order
                            || state.deck[step.order].owner == state.deck[other.focus].owner
                                && matches!(step.kind, Kind::Finesse(_))
                    })
                    .map(|step| step.id)
            })
            .collect();
        let mut seat = state.next_player(reacting);
        while seat != chain.giver {
            if let Some(&o) = state.hands[seat]
                .iter()
                .find(|&&o| !common[o].touched(state.deck[o].clued))
            {
                if !alternatives.intersect(common[o].inferred).is_empty() {
                    return true;
                }
            }
            seat = state.next_player(seat);
        }
        false
    }

    pub(super) fn release_retained_self(
        &mut self,
        state: &State,
        common: &mut [Thought],
        event: &Event,
        catchup: bool,
        last_clue_stalled: bool,
    ) -> u64 {
        let mut removed = Vec::new();
        if let Event::Clue { giver, target, list, .. } = event {
            self.chains.retain(|chain| {
                let owner = state.deck[chain.focus].owner;
                // A new clue on the focus hand can rule out an earlier reading,
                // even through a card the clue did not touch. Remove it before
                // considering whether another connection permits hesitation.
                let disproved = if list.is_empty() {
                    owner != *giver && chain.impossible(common)
                } else {
                    owner == *target && !common[chain.focus].possible.contains(chain.inference)
                };
                if disproved {
                    removed.push(chain.clone());
                }
                !disproved
            });
            return Self::remove_finesses(common, &removed);
        }
        let Event::Turn {
            current_player_index,
            ..
        } = *event
        else {
            return 0;
        };
        for (focus, alternatives) in self.demonstrated_focus.drain(..) {
            // Releasing an excluded interpretation also restores the notes on
            // its remaining connecting cards when the route was genuine.
            self.chains.retain(|chain| {
                let keep = chain.focus != focus || alternatives.contains(chain.inference);
                if !keep {
                    removed.push(chain.clone());
                }
                keep
            });
            let t = &mut common[focus];
            let literal = state.deck[focus]
                .identity
                .map(IdentitySet::singleton)
                .unwrap_or(IdentitySet(0));
            let ids = t.inferred.intersect(alternatives).union(literal);
            if !ids.is_empty() {
                t.inferred = ids;
                t.uncertain = false;
                t.info_lock = Some(ids);
            }
        }
        let previous = (state.player_count() + current_player_index - 1) % state.player_count();
        let last = state.history.iter().rev().skip(1).find(|e| {
            matches!(
                e,
                Event::Play { .. } | Event::Clue { .. } | Event::Discard { .. }
            )
        });
        let turn = state.turn.saturating_sub(1);
        let refused = previous == state.seat
            && (self.important_turn != Some(turn) && matches!(last, Some(Event::Clue { .. }))
                || matches!(last, Some(Event::Discard { failed: false, .. })));
        let hesitation: Vec<_> = self
            .chains
            .iter()
            .map(|chain| {
                let retained_by_receiver = previous == state.deck[chain.focus].owner
                    && last.is_some_and(|action| !matches!(action, Event::Play {order,..} if *order == chain.steps[0].order))
                    && matches!(chain.steps[0].kind, Kind::Finesse(_) | Kind::Hidden(_));
                if !(refused || previous == state.seat && matches!(last, Some(Event::Play { .. })) || retained_by_receiver)
                    || chain.turn >= turn
                    || chain.self_passback
                    || state.deck[chain.steps[0].order].owner != previous
                {
                    return false;
                }
                let first = chain.steps[0];
                let target = state.deck[chain.focus].owner;
                let distance = |seat| (state.player_count() + seat - chain.giver) % state.player_count();
                let delayed_own_finesse = catchup && previous == state.seat
                    && !matches!(first.kind, Kind::Bluff(_))
                    && !(1..distance(target)).contains(&distance(previous))
                    && state.hands[target].iter().copied()
                        .find(|&o| !common[o].touched(state.deck[o].clued))
                        .is_some_and(|o| state.deck[o].identity == Some(first.id));
                delayed_own_finesse || self.allows_hesitation(state, common, chain)
            })
            .collect();
        let delayed: Vec<_> = self
            .chains
            .iter()
            .map(|chain| self.deferred_by_unplayable(state, chain, previous, last))
            .collect();
        let mut deferred = hesitation.into_iter().zip(delayed);
        self.chains.retain_mut(|c| {
            let (may_hesitate, unplayable_meaning) = deferred.next().unwrap();
            let first = c.steps[0];
            let impossible = c.impossible(common);
            // Playing another card can decline a genuine or symmetric finesse.
            let skipped_finesse = c.last_advanced != Some(turn)
                && (c.symmetric || matches!(first.kind, Kind::Bluff(_) | Kind::Finesse(_)))
                && previous == state.seat
                && matches!(last, Some(Event::Play { order, .. }) if *order != first.order
                && common[*order].finesse.is_none_or(|played_index| {
                    common[first.order].finesse.is_none_or(|expected_index| {
                        played_index > expected_index
                            || played_index == expected_index && !common[first.order].hidden
                    })
                }));
            // Observers can reject a symmetric bluff when its visible
            // responder keeps the playable card and discards instead.
            let external_bluff = previous != state.seat
                && c.symmetric
                && matches!(first.kind, Kind::Bluff(_))
                && matches!(last, Some(Event::Discard { failed: false, .. }));
            // A prompt may wait for a useful clue. A stall from a seat
            // outside our hand refuses its symmetric reading.
            let stalled_prompt = c.symmetric
                && matches!(first.kind, Kind::Prompt)
                && last_clue_stalled
                && matches!(last, Some(Event::Clue { .. }))
                && self.important_turn != Some(turn);
            // A visible player may disprove an optional hidden layer by
            // playing another card. An older queued finesse keeps precedence.
            let skipped_layer = previous != state.seat
                && c.symmetric
                && matches!(first.kind, Kind::Hidden(_))
                && matches!(last, Some(Event::Play { order, .. }) if *order != first.order
                    && !c.old_inferred.iter().any(|(connector, _)| connector == order)
                    && common[*order].finesse.is_none_or(|played| {
                        common[first.order].finesse_index.is_none_or(|index| played > index)
                    }));
            // A visible responder can disprove a symmetric finesse by
            // keeping its playable card to discard or give an unimportant clue.
            let external_finesse = previous != state.seat
                && c.symmetric
                && matches!(first.kind, Kind::Finesse(_) | Kind::Hidden(_))
                && state.deck[first.order].identity == Some(first.id)
                && (self.important_turn != Some(turn) && matches!(last, Some(Event::Clue { .. }))
                    || matches!(last, Some(Event::Discard { failed: false, .. })));
            let discarded_instead_of_prompt = c.symmetric
                && previous == state.seat
                && matches!(first.kind, Kind::Prompt)
                && matches!(last, Some(Event::Discard { order, failed: false, .. })
                    if self.intentional_discard != Some(*order));
            let remove = impossible
                || (refused
                    || skipped_finesse
                    || external_bluff
                    || skipped_layer
                    || stalled_prompt
                    || external_finesse)
                    && !may_hesitate
                    && !unplayable_meaning
                    && !(state.level >= 5
                        && super::elimination::older_queued_finesse(state, common, first.order))
                    && c.turn < turn
                    && state.deck[first.order].owner == previous
                    && (stalled_prompt
                        || discarded_instead_of_prompt
                        || matches!(first.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_)))
                    && state.deck[first.order].identity.is_none_or(|face| {
                        face.rank <= state.stacks[usize::from(face.suit_index)] + 1
                    })
                    && common[first.order].rewind_face.is_none()
                    && (skipped_layer || !state.deck[first.order]
                        .clues
                        .iter()
                        .any(|r| r.turn > c.turn));
            c.self_passback |= may_hesitate;
            if remove {
                removed.push(c.clone());
            }
            !remove
        });
        Self::remove_finesses(common, &removed)
    }

    fn remove_finesses(common: &mut [Thought], removed: &[Chain]) -> u64 {
        for chain in removed {
            for s in &chain.steps {
                if chain.symmetric || matches!(s.kind, Kind::Known | Kind::Playable(_)) {
                    continue;
                }
                let t = &mut common[s.order];
                let expected = s.identities();
                let retained = t.inferred.subtract(expected);
                if retained.is_empty() || matches!(s.kind, Kind::Hidden(_)) {
                    t.inferred = chain
                        .old_inferred
                        .iter()
                        .find(|(order, _)| *order == s.order)
                        .map_or(t.possible, |(_, old)| old.intersect(t.possible));
                    t.finesse = t.previous_finesse.take();
                    t.chop_moved = chain.old_chop_moves & (1 << s.order) != 0;
                    t.hidden = false;
                } else {
                    t.inferred = retained;
                }
            }
            if common[chain.focus].possible.len() > 1 {
                common[chain.focus].inferred = common[chain.focus]
                    .inferred
                    .subtract(IdentitySet::singleton(chain.inference));
            }
        }
        let mut resets = 0;
        for chain in removed {
            let t = &mut common[chain.focus];
            if t.inferred.is_empty() && !t.reset {
                t.reset_inferences();
                resets |= 1 << chain.focus;
            }
        }
        resets
    }

    pub(super) fn demonstrated_on_play(
        &self,
        state: &State,
        event: &Event,
    ) -> Vec<(usize, Identity)> {
        let Event::Play {
            order,
            player_index,
            suit_index,
            rank,
        } = *event
        else {
            return Vec::new();
        };
        let face = Identity { suit_index, rank };
        let mut demonstrated = Vec::new();
        for chain in &self.chains {
            let step = chain.steps[0];
            if (state.deck[chain.focus].owner == state.seat || player_index == state.seat && matches!(step.kind, Kind::Hidden(_)))
                && step.order == order
                && state.deck[order].owner == player_index
                && step.accepts(face)
                && (matches!(step.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_))
                    || state.level < 5 && matches!(step.kind, Kind::Prompt))
                && !state.deck[order].clues.iter().any(|r| r.turn > chain.turn)
                && !demonstrated.contains(&(chain.focus, chain.inference))
            {
                demonstrated.push((chain.focus, chain.inference));
            }
        }
        demonstrated
    }

    pub(super) fn mark_bluff(&mut self, order: usize) {
        if !self.bluffs.contains(&order) {
            self.bluffs.push(order);
        }
    }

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
        demonstrated_chains: &[(usize, Identity)],
        ambiguous_prompt: bool,
        stomped_play: Option<usize>,
    ) {
        self.advance_chains(state, thoughts, event, ambiguous_prompt, stomped_play);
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
                        // The public interpretation can defer this connector when
                        // the reacting seat plays an older finesse first.
                        if self.chains.iter().any(|chain| {
                            !chain.symmetric
                                && chain.focus == w.focus
                                && chain.inference == w.inference
                                && chain.steps.first().is_some_and(|s| s.order == w.connector)
                        }) {
                            return true;
                        }
                        let t = &mut thoughts[w.focus];
                        t.inferred = t.inferred.subtract(IdentitySet::singleton(w.inference));
                    }
                    false
                });
                for (focus, mut ids) in demonstrated {
                    // A first finesse can demonstrate both a direct successor
                    // and a higher focus that needs one more blind play.
                    for &(order, id) in demonstrated_chains {
                        if order == focus {
                            ids = ids.union(IdentitySet::singleton(id));
                        }
                    }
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
                    || thoughts[order].gd
                    || thoughts[order].called_to_play
                    || thoughts[order].known
                    || thoughts[order]
                        .finesse
                        .is_some_and(|turn| turn < state.turn)
                    || thoughts[order].chop_moved
                {
                    continue;
                }
                let Some(id) = state.deck[order].identity else {
                    break;
                };
                if self.ignored_orders(state.turn, id) & (1 << order) != 0 {
                    break;
                }
                // A public playable copy is the connector. Playing it must
                // not look like a refusal of a second copy in a blind slot.
                if state.hands.iter().flatten().copied().any(|o| {
                    let card = &state.deck[o];
                    o != focus
                        && card.clued
                        && card.identity == Some(id)
                        && thoughts[o].inferred.only() == Some(id)
                }) {
                    break;
                }
                let stack = &mut stacks[usize::from(id.suit_index)];
                if id.rank != *stack + 1 {
                    break;
                }
                let inference = Identity {
                    suit_index: id.suit_index,
                    rank: id.rank + 1,
                };
                layers.push((order, id));
                if (clue.kind != 1 || inference.rank == clue.value)
                    && clue.matches_in(state.variant, inference)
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
        let intermediate = id.rank == needed.rank + 2
            && (state.level >= 13 && id.rank == 3
                || clue.kind == 0 && id.rank == 4 && state.is_critical(id));
        // A bluff may start a longer truthful connection when every later
        // card can be prompted or is already known.
        let longer = self.chains.iter().any(|c| {
            c.focus == focus
                && c.turn == state.turn
                && !c.symmetric
                && c.inference == id
                && state.deck[c.steps[0].order].owner == state.seat
                && matches!(c.steps[0].kind, Kind::Finesse(_))
                && c.steps.len() > 1
                && c.steps[1..]
                    .iter()
                    .all(|s| matches!(s.kind, Kind::Known | Kind::Playable(_) | Kind::Prompt))
        });
        if id.rank <= needed.rank
            || !(id.rank == needed.rank + 1 || intermediate && id.rank == needed.rank + 2 || longer)
        {
            return;
        }
        if chop
            && (clue.kind == 1 && (id.rank == 2 || id.rank == 5)
                || state.is_critical(id)
                    && (clue.kind == 1 || id.rank != 5)
                    && (!intermediate
                        || thoughts[focus].inferred.contains(id)
                            && thoughts[focus]
                                .inferred
                                .iter()
                                .any(|other| state.is_playable(other))))
        {
            return;
        }
        if self.chains.iter().any(|c| {
            c.focus == focus
                && c.turn == state.turn
                && !c.symmetric
                && state.deck[c.steps[0].order].owner != state.seat
        }) {
            return;
        }
        if state.hands.iter().flatten().any(|&o| {
            o != focus
                && state.deck[o].clued
                && !(state.deck[o].clues.len() == 1 && state.deck[o].clues[0].turn == state.turn)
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
        let truths: IdentitySet = if intermediate {
            blind
                .possible
                .iter()
                .filter(|&v| {
                    state.is_playable(v)
                        && state.deck[focus].possible.contains(Identity {
                            suit_index: v.suit_index,
                            rank: v.rank + 1,
                        })
                })
                .collect()
        } else {
            IdentitySet::singleton(needed).intersect(blind.possible)
        };
        // A truthful route followed by a prompt leaves the first blind
        // card's truthful notes in place, even if a one-step bluff
        // also explains the visible 3.
        let inferred = if longer {
            blind.inferred
        } else if !truths.is_empty() && !intermediate {
            truths
        } else {
            compatible.union(truths)
        };
        thoughts[order].inferred = inferred;
        thoughts[order].was_chop_moved |= thoughts[order].chop_moved;
        thoughts[order].chop_moved = false;
        thoughts[order]
            .first_touch
            .get_or_insert((state.current_player, state.turn));
        thoughts[order].mark_finesse(state.turn);
        self.mark_bluff(order);
        if longer {
            return;
        }
        let bluff_focus: IdentitySet = thoughts[focus]
            .possible
            .iter()
            .filter(|v| {
                (v.suit_index == id.suit_index || intermediate && clue.kind == 0)
                    && v.rank > state.stacks[v.suit_index as usize]
                    && v.rank <= id.rank
            })
            .collect();
        thoughts[focus].inferred = if clue.kind == 1 {
            thoughts[focus].inferred.union(bluff_focus)
        } else {
            // The same first play can represent an intermediate colour bluff
            // towards a higher rank than the visible truthful focus.
            let alternatives =
                self.chains
                    .iter()
                    .filter(|c| {
                        c.focus == focus
                            && c.turn == state.turn
                            && (c.steps.iter().all(|step| {
                                matches!(step.kind, Kind::Known | Kind::Playable(_) | Kind::Prompt)
                            }) || c.steps.first().is_some_and(|s| {
                                s.order == order && matches!(s.kind, Kind::Bluff(_))
                            }))
                    })
                    .map(|c| c.inference)
                    .collect();
            let direct = thoughts[focus]
                .inferred
                .iter()
                .filter(|&id| state.is_playable(id))
                .collect();
            bluff_focus
                .union(direct)
                .union(thoughts[focus].inferred.intersect(alternatives))
        };
    }
}

/// Reinterprets a refused visible finesse after the player has finished their
/// turn. The original clue inherits an ignore at the connecting suit and rank,
/// so a different legal connection can still be found during replay.
pub(super) fn rewind_if_refused(game: &mut Game, event: &Event) -> Result<Option<Game>, String> {
    if let Some(entry) = game.connections.clue_revision(game, event) {
        let mut ignored = game.connections.ignored.clone();
        ignored.push(entry);
        return super::rewind::rebuild_with_ignores(game, event, ignored).map(Some);
    }
    if let Some(ignored) = refused_revisions(game, event, false) {
        return super::rewind::rebuild_with_ignores(game, event, ignored).map(Some);
    }
    Ok(None)
}

/// During a rewind, reconsider the chains whose original clue just changed.
/// A newly inferred bluff in another seat may already have been refused in
/// the public history following that clue.
pub(super) fn refused_revisions(
    game: &mut Game,
    event: &Event,
    replaying: bool,
) -> Option<Vec<(usize, usize, Identity)>> {
    if !matches!(event, Event::Turn { .. }) {
        return None;
    }
    let s = &game.state;
    let last = s.history.iter().rev().find(|e| {
        matches!(
            e,
            Event::Play { .. } | Event::Discard { .. } | Event::Clue { .. }
        )
    });
    let actor = match last {
        Some(Event::Clue { giver, .. }) => *giver,
        // A scream, shout or generation discard can still refuse a
        // visible finesse. Only ordinary waiting cards defer to that signal.
        Some(Event::Play { player_index, .. } | Event::Discard { player_index, .. }) => {
            *player_index
        }
        _ => return None,
    };
    if let Some(Event::Discard { order: discarded, .. }) = last {
        if actor != s.seat && game.discard_state.is_none() && game.connections.intentional_discard != Some(*discarded) {
            for (turn, steps) in &game.connections.positional {
                let Some(&(order, ids)) = steps.iter().find(|&&(o, _)| s.hands[s.deck[o].owner].contains(&o)) else { continue };
                if s.deck[order].owner == actor && ids.iter().all(|id| s.is_basic_trash(id) || s.is_playable(id)) {
                    // Passing a positional play sends the original discard to the next eligible slot.
                    let Some(face) = s.deck[order].identity else { continue };
                    let entry = (*turn, order, face);
                    if !game.connections.ignored.contains(&entry) {
                        let mut ignored = game.connections.ignored.clone();
                        ignored.push(entry);
                        return Some(ignored);
                    }
                }
            }
        }
    }
    if actor == s.seat {
        return None;
    }
    let mut ignored = game.connections.ignored.clone();
    let mut passbacks = Vec::new();
    for (index, chain) in game.connections.chains.iter().enumerate() {
        let step = chain.steps[0];
        if replaying
            && !game
                .connections
                .ignored
                .iter()
                .any(|&(turn, _, _)| turn == chain.turn)
        {
            continue;
        }
        if let Some(Event::Discard {
            order,
            failed: true,
            ..
        }) = last
        {
            if s.deck[step.order].owner == actor
                && !chain.symmetric
                && s.is_playable(step.id)
                && matches!(step.kind, Kind::Prompt | Kind::HiddenPrompt)
                && !game.players[actor].thoughts[*order]
                    .possible
                    .contains(step.id)
                && !game.common.older_queued_finesse(s, step.order)
                && !game.connections.chains.iter().any(|other| {
                    other.focus == chain.focus
                        && !other.steps.iter().any(|conn| conn.order == step.order)
                })
            {
                let entry = chain.ignore_step(0);
                if !ignored.contains(&entry) {
                    ignored.push(entry);
                }
            }
            continue;
        }

        // A known connector in a symmetric reading can become urgent when
        // another suit queues a newer finesse on its downstream player.
        // This includes a giver who clued on the very turn they were due.
        let queued_known = chain.symmetric
            && matches!(step.kind, Kind::Known | Kind::Playable(_))
            && s.deck[step.order].owner == actor
            && s.is_playable(step.id)
            && (s.deck[chain.focus].owner == s.seat
                || chain.steps.iter().any(|c| s.deck[c.order].owner == s.seat))
            && chain.newer_finesse_queued(game)
            && s.deck[step.order]
                .clues
                .last()
                .is_none_or(|c| c.turn <= chain.turn);
        if queued_known
            && matches!(last, Some(Event::Clue { .. }))
            && game.connections.important_turn != Some(s.turn)
        {
            let entry = chain.ignore_step(0);
            if !ignored.contains(&entry) {
                ignored.push(entry);
            }
            continue;
        }
        // A refused symmetric finesse matters to an observer who owns
        // the focus or still owes a play further along the same route.
        let involves_us = s.deck[chain.focus].owner == s.seat
            || chain.steps.iter().any(|c| s.deck[c.order].owner == s.seat);
        // A useful clue can defer a prompt. An ordinary discard refuses
        // it, unless its own explicit convention accounts for the action.
        let refused_prompt = matches!(step.kind, Kind::Prompt | Kind::HiddenPrompt)
            && (matches!(last, Some(Event::Discard { order, failed: false, .. }) if game.connections.intentional_discard != Some(*order))
                || matches!(last, Some(Event::Clue { .. })) && game.last_clue_stall.is_some());
        if chain.symmetric && !involves_us
            || chain.turn >= s.turn
            || s.deck[step.order].owner != actor
            || !(matches!(step.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_))
                || refused_prompt)
            || !s.is_playable(step.id)
            || (matches!(last, Some(Event::Clue { .. }))
                && game.common.thoughts[step.order].focused
                && s.deck[step.order].clues.last().is_some_and(|c| c.turn > chain.turn))
            || game.level >= 5 && game.common.older_queued_finesse(s, step.order)
            || !matches!(step.kind, Kind::Bluff(_))
                && game
                    .connections
                    .allows_hesitation(s, &game.common.thoughts, chain)
            || game.connections.important_turn == Some(s.turn)
                && !matches!(step.kind, Kind::Bluff(_))
            || !matches!(step.kind, Kind::Bluff(_))
                && actor == s.deck[chain.focus].owner
                && (game.connections.chains.iter().any(|c| {
                    c.focus == chain.focus && !c.old_inferred.iter().any(|(o, _)| *o == step.order)
                }) || matches!(last, Some(Event::Play { .. }))
                    && game
                        .connections
                        .played_alternatives
                        .iter()
                        .any(|&(focus, orders)| {
                            focus == chain.focus && orders & (1 << step.order) == 0
                        }))
        {
            continue;
        }
        let blind = chain
            .steps
            .iter()
            .filter(|step| {
                matches!(step.kind, Kind::Finesse(_)) && s.deck[step.order].owner == actor
            })
            .count();
        let needed = chain
            .inference
            .rank
            .saturating_sub(s.stacks[usize::from(chain.inference.suit_index)] + 1);
        // A non-observer can pass back an ambiguous finesse once, provided
        // all ranks still required on that suit are on their blind plays.
        if blind > 1 && blind == usize::from(needed) && !chain.ambiguous_passback {
            passbacks.push(index);
            continue;
        }
        if game
            .connections
            .deferred_by_unplayable(s, chain, actor, last)
        {
            continue;
        }
        if let Some(Event::Play { order, .. }) = last {
            let played = &game.common.thoughts[*order];
            let expecting = &game.common.thoughts[step.order];
            // advance_chains already consumed a demonstrated connector. The
            // next step cannot have been refused by that same physical play.
            if chain.old_inferred.iter().any(|(o, _)| o == order)
                || played
                    .finesse
                    .is_some_and(|earlier| expecting.finesse.is_some_and(|now| earlier < now))
            {
                continue;
            }
        }
        let entry = chain.ignore_step(0);
        if !ignored.contains(&entry) {
            ignored.push(entry);
        }
    }
    for index in passbacks {
        game.connections.chains[index].ambiguous_passback = true;
    }
    (ignored.len() != game.connections.ignored.len()).then_some(ignored)
}

impl Connections {
    /// A shared connector can wait while another interpretation first needs a
    /// play from a different seat. The observer knows which readings are
    /// symmetric and can exclude those when considering a play of their own.
    fn deferred_by_unplayable(
        &self,
        state: &State,
        chain: &Chain,
        actor: usize,
        last: Option<&Event>,
    ) -> bool {
        let order = chain.steps[0].order;
        self.chains.iter().any(|other| {
            !(std::ptr::eq(other, chain) || other.symmetric && actor == state.seat)
                && (state.deck[other.steps[0].order].owner != actor || matches!(last, Some(Event::Play { .. })))
                && other.steps.iter().any(|conn| {
                    conn.order == order && conn.identities().iter().any(|id| {
                        id.rank > state.stacks[id.suit_index as usize] + 1
                            || matches!(last, Some(Event::Play { suit_index, rank, .. }) if id.suit_index == *suit_index && id.rank == rank + 1)
                    })
                })
        })
    }

    pub(super) fn contains_connector(&self, order: usize) -> bool {
        self.chains
            .iter()
            .any(|chain| chain.steps.iter().any(|step| step.order == order))
    }

    /// Transfer a discarded connector to the recipient of a sarcastic or
    /// gentleman's discard. If every genuine route on that turn depended
    /// on the lost connector, replay the clue ignoring that slot instead.
    pub(super) fn discarded(
        &mut self,
        state: &State,
        order: usize,
        face: Identity,
        transfers: &[usize],
    ) -> (bool, Option<(usize, usize, Identity)>) {
        let find = |c: &Chain| c.steps.iter().position(|step| step.order == order);
        let mut ignored = None;
        let mut replacement = None;
        for (position, chain) in self.chains.iter().enumerate() {
            let Some(index) = find(chain) else {
                continue;
            };
            if let [new_order] = transfers {
                replacement = Some(Step {
                    order: *new_order,
                    id: face,
                    kind: Kind::Known,
                });
                break;
            }
            if !transfers.is_empty()
                && transfers
                    .iter()
                    .all(|&o| state.deck[o].owner == chain.giver)
            {
                if let Some(&new_order) = transfers
                    .iter()
                    .find(|&&o| state.deck[o].identity.is_none_or(|id| id == face))
                {
                    let linked = transfers.iter().fold(0, |mask, &o| mask | (1 << o));
                    replacement = Some(Step {
                        order: new_order,
                        id: face,
                        kind: Kind::Playable(linked),
                    });
                    break;
                }
            }
            let alternate = self.chains.iter().enumerate().any(|(i, c)| {
                i != position
                    && !c.symmetric
                    && c.turn == chain.turn
                    && (i > position || find(c).is_none())
            });
            let revision = chain.ignore_step(index);
            if !alternate && !self.ignored.contains(&revision) {
                ignored = Some(revision);
                break;
            }
        }
        if let Some(step) = replacement {
            for chain in &mut self.chains {
                if let Some(index) = find(chain) {
                    chain.steps[index] = step;
                }
            }
            return (true, None);
        }
        (false, ignored)
    }
}

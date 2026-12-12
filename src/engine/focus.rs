//! Basic play connections and rank/colour save ambiguity.
//! Ported from H-Group focus-possible.js and connecting-cards.js.
use super::{beliefs::Game, playable_connection};
use crate::model::{Clue, Identity, IdentitySet, SuitKind};

#[derive(Clone, Copy, Debug)]
pub(super) enum Kind {
    Playable(u64),
    Known,
    Prompt,
    HiddenPrompt,
    Finesse(IdentitySet),
    Bluff(IdentitySet),
    Hidden(IdentitySet),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Step {
    pub order: usize,
    pub id: Identity,
    pub kind: Kind,
}

impl Step {
    pub fn identities(self) -> IdentitySet {
        match self.kind {
            Kind::Bluff(ids) | Kind::Finesse(ids) | Kind::Hidden(ids) => ids,
            _ => IdentitySet::singleton(self.id),
        }
    }

    pub fn accepts(self, face: Identity) -> bool {
        self.identities().contains(face)
    }
}

fn complexity(game: &Game, target: usize, steps: &[Step]) -> (bool, bool, usize, usize) {
    let own = |step: &Step| game.state.deck[step.order].owner == target;
    let first_on_target = steps
        .iter()
        .find(|step| !matches!(step.kind, Kind::Known | Kind::Playable(_)))
        .is_some_and(own);
    if !first_on_target {
        return (false, false, 0, 0);
    }
    (
        true,
        steps.iter().any(|step| {
            matches!(step.kind, Kind::Bluff(_)) && game.thoughts[step.order].rewind_face.is_none()
        }),
        steps
            .iter()
            .filter(|s| {
                own(s) && matches!(s.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_))
            })
            .count(),
        steps
            .iter()
            .filter(|s| own(s) && matches!(s.kind, Kind::Prompt | Kind::HiddenPrompt))
            .count(),
    )
}

fn after_giver(game: &Game, giver: usize, seat: usize) -> usize {
    (seat + game.state.player_count() - giver) % game.state.player_count()
}

pub(super) fn prompt(game: &Game, order: usize, id: Identity) -> bool {
    prompt_with_pink(game, order, id, false)
}

fn prompt_with_pink(game: &Game, order: usize, id: Identity, force_pink: bool) -> bool {
    let card = &game.state.deck[order];
    let thought = &game.thoughts[order];
    let variant = game.state.variant;
    card.clued
        && (force_pink
            || !variant.suit_kind(id.suit_index).pinkish()
            || super::variant_policy::known_as(variant, thought.possible, SuitKind::pinkish)
            || !card.clues.first().is_some_and(|first| {
                first.clue.kind == 1
                    && first.clue.value != id.rank
                    && card.clues.iter().all(|h| h.clue == first.clue)
            }))
        && thought.possible.contains(id)
        && thought.info_lock.is_none_or(|lock| lock.contains(id))
        && thought.inferred.only().is_none_or(|value| value == id)
        && card
            .clues
            .iter()
            .any(|history| history.clue.matches_in(game.state.variant, id))
}

struct Search<'a> {
    game: &'a Game,
    giver: usize,
    target: usize,
    list: &'a [usize],
    direct: bool,
    symmetric: bool,
    receiver_ranks: u8,
    receiver_layers: bool,
}

impl Search<'_> {
    fn own_bluffable(&self, focus: usize, order: usize) -> IdentitySet {
        self.bluffable_from(
            focus,
            self.game.players[self.game.state.seat].thoughts[order].inferred,
        )
    }

    /// One truthful blind play on the observer can retain a bluff reading.
    /// A second required blind play tells that observer the first was genuine.
    fn possibly_bluffed(&self, focus: usize, steps: &[Step]) -> Option<usize> {
        let first = steps.first()?;
        let state = &self.game.state;
        if state.deck[first.order].owner != state.seat
            || !matches!(first.kind, Kind::Finesse(_))
            || steps[1..]
                .iter()
                .any(|s| matches!(s.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_)))
        {
            return None;
        }
        let ids = self.own_bluffable(focus, first.order);
        (!ids.is_empty()
            && state.deck[first.order]
                .identity
                .is_none_or(|face| ids.contains(face)))
        .then_some(first.order)
    }

    fn giver_likely_has(&self, id: Identity) -> bool {
        let s = &self.game.state;
        let mut matches = s.hands[self.giver].iter().copied().filter(|&order| {
            let card = &self.game.players[self.giver].thoughts[order];
            card.touched(s.deck[order].clued) && card.inferred.contains(id)
        });
        matches.next().is_some_and(|first| {
            self.game.players[self.giver].thoughts[first].inferred.len() <= 2 || matches.next().is_some()
        })
    }

    fn bluffable_from(&self, focus: usize, pool: IdentitySet) -> IdentitySet {
        self.bluffable_for(focus, self.game.state.seat, pool)
    }

    fn bluffable_for(&self, focus: usize, reacting: usize, pool: IdentitySet) -> IdentitySet {
        let game = self.game;
        let s = &game.state;
        let Some(history) = s.deck[focus].clues.last() else {
            return IdentitySet(0);
        };
        let clue = history.clue;
        if game.level < 11
            || game.hypothetical && reacting == s.seat
            || s.next_player(self.giver) != reacting
            || clue.kind == 0 && self.target == reacting
        {
            return IdentitySet(0);
        }
        pool.iter()
            .filter(|&id| {
                s.is_playable(id)
                    && (id.rank == 5
                        || clue.kind == 1 && clue.value != id.rank + 1
                        || !game.thoughts[focus].possible.contains(Identity {
                            rank: id.rank + 1,
                            ..id
                        }))
                    && !s.hands[reacting].iter().any(|&o| {
                        let t = &game.players[reacting].thoughts[o];
                        id.rank > 1
                            && (t.finesse.is_some() || t.gd)
                            && t.possible.contains(Identity {
                                rank: id.rank - 1,
                                ..id
                            })
                    })
            })
            .collect()
    }

    /// Only a freely chosen colour can distinguish prompts on an all-rainbow touch.
    fn rainbow_mismatch(&self, focus: usize, order: usize, needed: Identity) -> bool {
        let game = self.game;
        let s = &game.state;
        let Some(clue) = s.deck[focus].clues.last().map(|record| record.clue) else {
            return false;
        };
        if clue.kind != 0
            || !s.variant.suit_kind(needed.suit_index).rainbowish()
            || game.thoughts[order]
                .possible
                .iter()
                .all(|id| s.variant.suit_kind(id.suit_index).rainbowish())
            || !self.list.iter().all(|&o| {
                if self.target == s.seat {
                    game.players[s.seat].thoughts[o]
                        .possible
                        .iter()
                        .all(|id| s.variant.suit_kind(id.suit_index).rainbowish())
                } else {
                    s.deck[o]
                        .identity
                        .is_some_and(|id| s.variant.suit_kind(id.suit_index).rainbowish())
                }
            })
        {
            return false;
        }
        let matches_touch = |choice| {
            let touched = s.touched(self.target, choice);
            touched.len() == self.list.len() && touched.iter().all(|o| self.list.contains(o))
        };
        let mut choices = s.deck[order]
            .clues
            .iter()
            .map(|r| r.clue)
            .filter(|&old| old.kind == 0 && matches_touch(old));
        choices.clone().any(|old| old != clue) && !choices.any(|old| old == clue)
    }

    /// A visible clued copy can connect only if the holder can reach it
    /// through successive playable prompts in their physical hand order.
    fn non_prompt_copy(&self, focus: usize, needed: Identity, ignored: u64) -> bool {
        let state = &self.game.state;
        let active = |o: usize| {
            let card = &state.deck[o];
            o != focus
                && card.clued
                && ignored & (1 << o) == 0
                && !(self.list.contains(&o) && card.clues.len() == 1)
        };
        state.hands.iter().enumerate().any(|(seat, hand)| {
            if seat == self.giver {
                return false;
            }
            let Some(copy) = hand
                .iter()
                .copied()
                .find(|&o| active(o) && state.deck[o].identity == Some(needed))
            else {
                return false;
            };
            let mut stacks = state.stacks.clone();
            for order in hand
                .iter()
                .copied()
                .filter(|&o| active(o) && prompt(self.game, o, needed))
            {
                if order == copy {
                    return false;
                }
                let Some(face) = state.deck[order].identity else {
                    return true;
                };
                let stack = &mut stacks[usize::from(face.suit_index)];
                if *stack + 1 != face.rank {
                    return true;
                }
                *stack = face.rank;
            }
            true
        })
    }

    fn known(&self, order: usize, needed: Identity) -> bool {
        let game = self.game;
        let s = &game.state;
        let card = &s.deck[order];
        let t = &game.thoughts[order];
        let linked = game.common.linked_orders
            | if card.owner == s.seat {
                game.players[s.seat].linked_orders
            } else {
                0
            };
        if !t.touched(card.clued)
            || card.identity.is_some_and(|id| id != needed)
            || linked & (1 << order) != 0
            || t.uncertain
                && self.giver == s.seat
                && game.connections.unverified_connection(s, order)
        {
            return false;
        }
        let mut inferred = t.inferred;
        if card.owner != self.giver {
            // Earlier ranks of this suit will already have been played by the
            // time the connector is due. Only its giver lacks this deduction.
            inferred = inferred
                .iter()
                .filter(|v| v.suit_index != needed.suit_index || v.rank >= needed.rank)
                .collect();
            if card.owner != s.seat {
                if let Some(promised) = game.connections.revealed_focus(order) {
                    inferred = inferred.intersect(IdentitySet::singleton(promised));
                }
            }
        }
        t.possible
            .only()
            .or_else(|| t.info_lock.and_then(IdentitySet::only))
            .or_else(|| inferred.only())
            == Some(needed)
    }

    fn known_order(&self, id: Identity, eligible: impl Fn(usize) -> bool) -> Option<usize> {
        let s = &self.game.state;
        (0..s.player_count())
            .map(|offset| (self.giver + offset) % s.player_count())
            .find_map(|seat| {
                // Upstream checks the physical order for truthiness after
                // searching each hand. Order zero is a valid but skipped match.
                s.hands[seat]
                    .iter()
                    .copied()
                    .find(|&o| eligible(o) && self.known(o, id))
                    .filter(|&order| order != 0)
            })
    }

    /// The giver can privately identify a card when every other inferred
    /// copy is accounted for, apart from one card the observer could hold.
    fn asymmetric_known(&self, needed: Identity, ignored: u64, stacks: &[u8]) -> Option<usize> {
        let game = self.game;
        let s = &game.state;
        let giver = &game.players[self.giver];
        let observer = &game.players[s.seat];
        s.hands[self.giver].iter().copied().find(|&order| {
            if ignored & (1 << order) != 0 || s.deck[order].identity != Some(needed) {
                return false;
            }
            let mut missing = None;
            for id in game.thoughts[order].inferred.iter() {
                let visible = s
                    .hands
                    .iter()
                    .flatten()
                    .filter(|&&other| {
                        giver.identity(
                            s,
                            other,
                            self.giver == s.seat,
                            s.deck[other].owner == self.giver,
                        ) == Some(id)
                    })
                    .count();
                // Connected plays have already advanced this hypothetical stack.
                let projected = s.stacks[usize::from(id.suit_index)] < id.rank
                    && id.rank <= stacks[usize::from(id.suit_index)];
                let accounted = usize::from(s.base_count(id))
                    + usize::from(projected)
                    + visible
                    + usize::from(id == needed);
                match usize::from(s.variant.copies(id)).saturating_sub(accounted) {
                    0 => {}
                    1 if missing.is_none() => missing = Some(id),
                    _ => return false,
                }
            }
            missing.is_none_or(|id| {
                s.hands[s.seat]
                    .iter()
                    .any(|&o| ignored & (1 << o) == 0 && observer.thoughts[o].possible.contains(id))
            })
        })
    }

    /// Replaying a revealed hand can expose several hidden prompts in a row.
    /// The receiver can then supply the still-missing card from their hand.
    fn own_prompt_layers(&self, needed: Identity, ignored: u64) -> Option<(Vec<Step>, Step)> {
        let game = self.game;
        let s = &game.state;
        if !self.symmetric || s.seat == self.giver || s.seat == self.target || game.level < 5 {
            return None;
        }
        let eligible = |o: usize| ignored & (1 << o) == 0;
        let mut stacks = s.stacks.clone();
        let mut layers = Vec::new();
        for order in s.hands[s.seat]
            .iter()
            .copied()
            .filter(|&o| eligible(o) && prompt(game, o, needed))
        {
            let face = game.thoughts[order].rewind_face?;
            if face.suit_index == needed.suit_index
                || stacks[usize::from(face.suit_index)] + 1 != face.rank
            {
                return None;
            }
            stacks[usize::from(face.suit_index)] = face.rank;
            layers.push(Step {
                order,
                id: face,
                kind: Kind::HiddenPrompt,
            });
        }
        if layers.is_empty() {
            return None;
        }
        // A revealed playable prompt is a hidden layer. Once it is removed,
        // try our own blind slot before hypothesizing a play by the recipient.
        if self.receiver_ranks & (1 << needed.rank) == 0 {
            if let Some(order) = s.hands[s.seat]
                .iter()
                .copied()
                .find(|&o| eligible(o) && !game.thoughts[o].touched(s.deck[o].clued))
            {
                let t = &game.players[s.seat].thoughts[order];
                if t.inferred.contains(needed)
                    && game.players[s.seat]
                        .identity(s, order, false, false)
                        .is_none_or(|id| id == needed)
                {
                    return Some((
                        layers,
                        Step {
                            order,
                            id: needed,
                            kind: Kind::Finesse(IdentitySet::singleton(needed)),
                        },
                    ));
                }
            }
        }
        let hand = &s.hands[self.target];
        let (order, kind) = if let Some(o) = hand
            .iter()
            .copied()
            .find(|&o| eligible(o) && prompt(game, o, needed))
        {
            (o, Kind::Prompt)
        } else {
            (
                hand.iter()
                    .copied()
                    .find(|&o| eligible(o) && !game.thoughts[o].touched(s.deck[o].clued))?,
                Kind::Finesse(IdentitySet::singleton(needed)),
            )
        };
        game.thoughts[order].possible.contains(needed).then_some((
            layers,
            Step {
                order,
                id: needed,
                kind,
            },
        ))
    }

    fn path(&self, focus: usize, id: Identity) -> Option<Vec<Step>> {
        self.find_path(focus, id, true, None)
    }

    fn find_path(
        &self,
        focus: usize,
        id: Identity,
        possibly_bluff: bool,
        asymmetric: Option<&mut u64>,
    ) -> Option<Vec<Step>> {
        let state = &self.game.state;
        if id.rank <= state.stacks[usize::from(id.suit_index)] + 1
            || id.rank > state.max_ranks[usize::from(id.suit_index)]
        {
            return None;
        }
        self.through_rank(
            focus,
            Identity {
                rank: id.rank - 1,
                ..id
            },
            possibly_bluff,
            asymmetric,
        )
    }

    fn through_rank(
        &self,
        focus: usize,
        last: Identity,
        possibly_bluff: bool,
        asymmetric: Option<&mut u64>,
    ) -> Option<Vec<Step>> {
        self.through_rank_mode(focus, last, possibly_bluff, asymmetric, false, None)
    }

    fn through_rank_mode(
        &self,
        focus: usize,
        last: Identity,
        possibly_bluff: bool,
        mut asymmetric: Option<&mut u64>,
        own_trash: bool,
        first_order: Option<usize>,
    ) -> Option<Vec<Step>> {
        let game = self.game;
        let s = &game.state;
        let start = s.stacks[usize::from(last.suit_index)] + 1;
        if last.rank < start || last.rank > s.max_ranks[usize::from(last.suit_index)] {
            return None;
        }
        let mut steps = vec![];
        let mut used = 1u64 << focus;
        let mut blind = 0;
        let mut path_stacks = s.stacks.clone();
        let rank_clue = s.deck[focus].clues.last().filter(|c| c.clue.kind == 1);
        let focus_thought = &game.thoughts[focus];
        let rank_save = rank_clue.is_some()
            && focus_thought.first_chop
            && s.deck[focus].clues.len() == 1
            && focus_thought
                .possible
                .iter()
                .any(|id| s.is_critical(id) || id.rank == 2 && !s.is_basic_trash(id));
        let positional = rank_clue.is_some_and(|history| {
            self.direct && super::variant_policy::positional(game, self.target, self.list, history.clue) == Some(focus)
        });
        for rank in start..=last.rank {
            let prior_steps = steps.len();
            let needed = Identity {
                suit_index: last.suit_index,
                rank,
            };
            let skip = if (possibly_bluff || own_trash) && game.level >= 11 && rank == start {
                game.connections.ignored_first_slots(s)
            } else {
                game.connections.ignored_orders(s.turn, needed)
            };
            let skip = if rank == start { skip | first_order.map_or(0, |o| !(1 << o)) } else { skip };
            let skip_or_used = skip | used;
            let eligible = |o: usize| {
                skip_or_used & (1 << o) == 0
                    && !(self.list.contains(&o) && s.deck[o].clues.len() == 1)
            };
            // Known connecting plays take precedence over prompting/blind play.
            // A card touched by this clue may supply a known connector when
            // its face is certain or the focus already excludes that rank.
            let known = self.known_order(needed, |order| {
                skip_or_used & (1 << order) == 0
                    && (eligible(order)
                        || game.thoughts[order].possible.len() == 1
                        || !game.thoughts[focus].inferred.contains(needed))
            });
            let mut own_unknown = None;
            let mut receiver_unknown = None;
            let mut layered_paths = Vec::new();
            let mut found = known.map(|order| Step {
                order,
                id: needed,
                kind: Kind::Known,
            });
            let ignored = self
                .list
                .iter()
                .copied()
                .filter(|&o| s.deck[o].clues.len() == 1)
                .fold(used | skip, |mask, order| mask | (1 << order));
            if found.is_none() {
                found = playable_connection::visible_at_stacks(
                    game,
                    self.giver,
                    needed,
                    ignored,
                    &path_stacks,
                )
                .map(|(order, linked)| Step {
                    order,
                    id: needed,
                    kind: Kind::Playable(linked),
                });
            }
            if found.is_none() {
                found = self
                    .asymmetric_known(needed, ignored, &path_stacks)
                    .map(|order| Step {
                        order,
                        id: needed,
                        kind: Kind::Known,
                    });
            }
            if found.is_none() {
                if let Some((layers, terminal)) = self.own_prompt_layers(needed, ignored) {
                    for layer in layers {
                        used |= 1 << layer.order;
                        steps.push(layer);
                    }
                    found = Some(terminal);
                }
            }
            if found.is_none() {
                let n = s.player_count();
                let seats = std::iter::once(self.target).chain(
                    (1..n)
                        .map(|d| (self.giver + n - d) % n)
                        .filter(|&p| p != self.target),
                );
                'seats: for seat in seats {
                    if self.giver == s.seat && game.connections.proving_finesse(game, seat) {
                        continue;
                    }
                    if own_trash && seat != s.seat && focus_thought.inferred.len() > 1
                        && s.hands[seat].iter().any(|&o| game.thoughts[o].finesse.is_some()) {
                        continue;
                    }
                    if game.hypothetical && seat == s.seat {
                        continue;
                    }
                    if seat == self.target
                        && self.direct
                        // An external blind play establishes that a rank clue is
                        // indirect. Its receiver may supply the next connector.
                        && (blind == 0 || rank_clue.is_none() || rank_save || positional)
                        && (self.giver == s.seat || self.target == s.seat)
                    {
                        // A direct-looking clue may still prompt us when
                        // the focus physically excludes the connecting face.
                        let own_connect = seat == s.seat
                            && self.giver != s.seat
                            && !game.players[s.seat].thoughts[focus]
                                .possible
                                .contains(needed);
                        if !own_connect {
                            continue;
                        }
                    }
                    // Level one permits a single forward blind connection.
                    let forward = after_giver(game, self.giver, seat)
                        < after_giver(game, self.giver, self.target);
                    let hand = &s.hands[seat];
                    let receiver_hidden = self.receiver_ranks != 0 && seat == self.target;
                    let face_of = |o: usize| {
                        if receiver_hidden {
                            game.thoughts[o].possible.only()
                        } else {
                            s.deck[o].identity
                        }
                    };
                    let mut hidden = Vec::new();
                    let mut stacks = s.stacks.clone();
                    let mut prompted = None;
                    for o in hand
                        .iter()
                        .copied()
                        .filter(|&o| eligible(o) && prompt(game, o, needed))
                    {
                        if self.rainbow_mismatch(focus, o, needed) {
                            break;
                        }
                        if let Some(face) = face_of(o).filter(|face| *face != needed) {
                            if game.level < 5
                                || seat == self.target
                                || stacks[face.suit_index as usize] + 1 != face.rank
                                || self.giver == s.seat
                                    && s.hands[self.giver].iter().any(|&v| {
                                        s.deck[v].clued
                                            && game.players[self.giver].thoughts[v]
                                                .inferred
                                                .contains(needed)
                                    })
                            {
                                continue 'seats;
                            }
                            stacks[face.suit_index as usize] = face.rank;
                            hidden.push(Step {
                                order: o,
                                id: face,
                                kind: Kind::HiddenPrompt,
                            });
                            continue;
                        }
                        prompted = Some(o);
                        break;
                    }
                    if prompted.is_none() && s.variant.suit_kind(needed.suit_index).pinkish() {
                        let blind_slot = hand
                            .iter()
                            .copied()
                            .find(|&o| eligible(o) && !game.thoughts[o].touched(s.deck[o].clued));
                        let allow_mismatched = blind_slot.is_none_or(|o| {
                            if seat == s.seat {
                                !game.players[seat].thoughts[o].possible.contains(needed)
                                    || game.thoughts[o]
                                        .rewind_face
                                        .is_some_and(|face| face != needed)
                            } else {
                                game.level < 11
                                    || !game.thoughts[o].possible.iter().any(|id| s.is_playable(id))
                            }
                        });
                        if allow_mismatched {
                            prompted = hand
                                .iter()
                                .copied()
                                .find(|&o| eligible(o) && prompt_with_pink(game, o, needed, true))
                                .filter(|&o| face_of(o).is_none_or(|face| face == needed));
                        }
                    }
                    if let Some(o) = prompted {
                        if seat == s.seat
                            && (s.deck[focus].identity == Some(needed) && prompt(game, o, needed)
                                || game.players[seat]
                                    .identity(s, o, false, false)
                                    .is_some_and(|id| id != needed)
                                || !game.players[seat].thoughts[o].possible.contains(needed))
                        {
                            continue;
                        }
                        let step = Step {
                            order: o,
                            id: needed,
                            kind: Kind::Prompt,
                        };
                        if receiver_hidden {
                            receiver_unknown = Some(step);
                            continue;
                        }
                        // A masked playable must be tried before treating the same
                        // order as a prompt, even on a symmetric route.
                        if seat == s.seat
                            && s.deck[o].identity.is_none()
                            && (!self.symmetric
                                || playable_connection::own(
                                    game,
                                    self.giver,
                                    needed,
                                    ignored,
                                    &path_stacks,
                                )
                                .is_some())
                        {
                            if !game.hypothetical {
                                own_unknown = Some(step);
                            }
                            continue;
                        }
                        for layer in hidden {
                            used |= 1 << layer.order;
                            steps.push(layer);
                        }
                        found = Some(step);
                        break;
                    }
                    // find_own_finesses can explain the actual visible focus
                    // through a first blind slot on us. A subsequent forward
                    // finesse can connect normally in somebody else's hand.
                    let own_route = s.deck[focus].identity.is_some_and(|id| {
                        id.suit_index == last.suit_index && id.rank == last.rank + 1
                    }) && !game.hypothetical;
                    let first_on_us = own_route && seat == s.seat && steps.is_empty();
                    let follows_our_blind = own_route
                        && steps.first().is_some_and(|step| {
                            s.deck[step.order].owner == s.seat
                                && s.deck[step.order].identity.is_none()
                                && matches!(step.kind, Kind::Finesse(_))
                        });
                    // find_own_finesses can see every blind play between giver
                    // and receiver when testing a symmetric reading at level one.
                    let public_forward = self.symmetric
                        && forward
                        && seat != s.seat
                        && steps.iter().all(|step| {
                            !matches!(step.kind, Kind::Finesse(_))
                                || (s.deck[step.order].owner != s.seat
                                    && s.deck[step.order].identity == Some(step.id))
                        });
                    if game.level == 1
                        && ((!forward
                            && !(seat == s.seat && (self.symmetric || seat == self.target))
                            && !first_on_us)
                            || (blind > 0 && !follows_our_blind && !public_forward))
                    {
                        continue;
                    }
                    let mut candidates = hand.iter().copied().filter(|&o| {
                        used & (1 << o) == 0 && !game.thoughts[o].touched(s.deck[o].clued)
                    });
                    let mut finesse_ids = IdentitySet::singleton(needed);
                    let order = loop {
                        let Some(o) = candidates.next() else {
                            break None;
                        };
                        // A rewound card on us is no longer an unknown
                        // self-finesse. At level one it only participates in
                        // the ordinary forward search, including on replay.
                        if skip & (1 << o) != 0
                            || game.level == 1
                                && !forward
                                && seat == s.seat
                                && game.thoughts[o].rewind_face.is_some()
                        {
                            break None;
                        }
                        match face_of(o) {
                            Some(face)
                                if !(face != needed
                                    && seat == s.seat
                                    && game.thoughts[o].rewind_face == Some(face))
                                    && s.hands.iter().enumerate().any(|(p, hand)| {
                                        p != self.giver
                                            && hand.iter().copied().any(|other| {
                                                other != o
                                                    && (!self.list.contains(&other)
                                                        || s.deck[other].clues.len() > 1)
                                                    && game.thoughts[other]
                                                        .touched(s.deck[other].clued)
                                                    && s.deck[other].identity == Some(face)
                                            })
                                    }) =>
                            {
                                break None
                            }
                            Some(face) if face != needed => {
                                // Layering in the recipient’s hand is checked in the physical rank route.
                                if game.level < 5
                                    || seat == self.target && !self.receiver_layers
                                    || stacks[usize::from(face.suit_index)] + 1 != face.rank
                                    || self.giver == s.seat
                                        && s.hands[self.giver].iter().any(|&v| {
                                            let thought = &game.players[self.giver].thoughts[v];
                                            thought.touched(s.deck[v].clued)
                                                && thought.inferred.contains(needed)
                                        })
                                {
                                    break None;
                                }
                                // A refused bluff cannot re-enter the same search
                                // as a hidden layer in the truthful route.
                                if self.giver == s.seat && steps.is_empty() && hidden.is_empty()
                                    && !self.bluffable_for(focus, seat, IdentitySet::singleton(face)).is_empty()
                                    && self.giver_likely_has(face)
                                {
                                    break None;
                                }
                                stacks[usize::from(face.suit_index)] = face.rank;
                                hidden.push(Step {
                                    order: o,
                                    id: face,
                                    kind: Kind::Hidden(IdentitySet::singleton(face)),
                                });
                            }
                            _ if game.thoughts[o].possible.contains(needed)
                                && (seat != s.seat
                                    || game.players[s.seat].thoughts[o]
                                        .possible
                                        .contains(needed)) =>
                            {
                                break Some(o)
                            }
                            None if seat == s.seat && steps.is_empty() && last.rank > start => {
                                // find_own_finesses can retry a bluff as a true
                                // multi-card connection. Its first blind card
                                // keeps the playable identities it could hold.
                                let ids = self.own_bluffable(focus, o);
                                if ids.is_empty() {
                                    break None;
                                }
                                finesse_ids = ids;
                                break Some(o);
                            }
                            _ => break None,
                        }
                    };
                    let Some(order) = order else {
                        continue;
                    };
                    if s.hands.iter().enumerate().any(|(p, h)| {
                        p != self.giver
                            && h.iter().copied().any(|o| {
                                eligible(o) && s.deck[o].clued && s.deck[o].identity == Some(needed)
                            })
                    }) {
                        continue;
                    }
                    for layer in hidden {
                        used |= 1 << layer.order;
                        steps.push(layer);
                    }
                    let order = if seat == s.seat && game.layers.active(s.turn) {
                        let Some((layers, terminal)) =
                            game.layers.path(game, needed, order, used, skip)
                        else {
                            continue;
                        };
                        layered_paths.push((terminal, layers));
                        terminal
                    } else {
                        order
                    };
                    let step = Step {
                        order,
                        id: finesse_ids.iter().next()?,
                        kind: Kind::Finesse(finesse_ids),
                    };
                    if receiver_hidden
                        && !(self.receiver_layers && s.deck[order].identity == Some(needed))
                    {
                        receiver_unknown = Some(step);
                        continue;
                    }
                    if !self.symmetric && seat == s.seat && s.deck[order].identity.is_none() {
                        if !game.hypothetical {
                            own_unknown = Some(step);
                        }
                        continue;
                    }
                    found = Some(step);
                    break;
                }
            }
            if found.is_none() {
                found = playable_connection::own(game, self.giver, needed, ignored, &path_stacks)
                    .map(|(order, linked)| Step {
                        order,
                        id: needed,
                        kind: Kind::Playable(linked),
                    });
            }
            // The observer checks an already clued prompt before the receiver's
            // hidden slot. Self-rank priority applies to blind plays only.
            let own_prompt = own_unknown
                .as_ref()
                .is_some_and(|step| matches!(step.kind, Kind::Prompt));
            let fallback = if self.receiver_ranks & (1 << rank) != 0 && !own_prompt {
                receiver_unknown.or(own_unknown)
            } else {
                own_unknown.or(receiver_unknown)
            };
            let step = found.or(fallback).or_else(|| {
                let guessed = asymmetric.as_deref_mut()?;
                // As the clue recipient we can see a clued copy in the giver's
                // hand and consider that the giver privately identifies it.
                let order = s.hands[self.giver].iter().copied().find(|&o| {
                    eligible(o) && s.deck[o].clued && s.deck[o].identity == Some(needed)
                })?;
                if order == 0 {
                    return None;
                }
                if game.common.unknown_plays & (1 << order) == 0
                    || game.players[self.giver].identity(s, order, true, false) != Some(needed)
                {
                    *guessed |= 1 << order;
                }
                Some(Step {
                    order,
                    id: needed,
                    kind: Kind::Known,
                })
            })?;
            let card = &s.deck[step.order];
            if game.level == 1 && card.owner == s.seat {
                // A prompt with a revealed face can connect publicly. A
                // masked self-prompt cannot follow a finesse at level one.
                match step.kind {
                    Kind::Prompt if blind > 0 && card.identity.is_none() => return None,
                    Kind::Finesse(_) if !steps.is_empty() => return None,
                    _ => {}
                }
            }
            if matches!(step.kind, Kind::Finesse(_)) {
                blind += 1;
            }
            if matches!(step.kind, Kind::Finesse(_)) {
                if let Some((_, layers)) = layered_paths
                    .into_iter()
                    .find(|(terminal, _)| *terminal == step.order)
                {
                    for layer in layers {
                        used |= 1 << layer.order;
                        steps.push(layer);
                    }
                }
            }
            used |= 1 << step.order;
            steps.push(step);
            for connector in &steps[prior_steps..] {
                let suit = s.deck[connector.order]
                    .identity
                    .unwrap_or(connector.id)
                    .suit_index;
                path_stacks[usize::from(suit)] += 1;
            }
        }
        Some(steps)
    }
}

/// The recipient may infer a connector from the giver's own hand. If the
/// focus could be that connector, the giver must distinguish it from the
/// critical higher card. Other guesses rank below ordinary interpretations.
fn add_giver_connections(
    search: &Search<'_>,
    focus: usize,
    direct: IdentitySet,
    paths: &mut Vec<(Identity, Vec<Step>)>,
) {
    let game = search.game;
    let s = &game.state;
    if search.target != s.seat || search.giver == s.seat {
        return;
    }
    let giver = &game.players[search.giver];
    let mut existing = direct.union(paths.iter().map(|(id, _)| *id).collect());
    let mut guesses = Vec::new();
    for id in game.thoughts[focus].inferred.iter() {
        if existing.contains(id)
            || s.is_basic_trash(id)
            || !s.hands[search.giver].iter().any(|&o| {
                s.deck[o].clued
                    && s.deck[o]
                        .identity
                        .is_some_and(|face| face.suit_index == id.suit_index && face.rank < id.rank)
            })
            || search.path(focus, id).is_some()
        {
            continue;
        }
        // find_own_finesses refuses a focus already supplied by a known
        // connection, including another newly touched card in our own hand.
        let skip = game.connections.ignored_orders(
            s.turn,
            Identity {
                suit_index: id.suit_index,
                rank: s.stacks[id.suit_index as usize] + 1,
            },
        );
        let known = search.known_order(id, |o| skip & (1 << o) == 0);
        if known.is_some_and(|order| order != focus) {
            continue;
        }
        let mut asymmetric = 0u64;
        let Some(steps) = search.find_path(focus, id, true, Some(&mut asymmetric)) else {
            continue;
        };
        let mut valid = true;
        for step in &steps {
            if s.deck[step.order].owner == search.giver
                && matches!(step.kind, Kind::Known)
                && existing.contains(step.id)
            {
                if giver.thoughts[step.order]
                    .inferred
                    .iter()
                    .all(|i| i == step.id || i == id && s.is_critical(i))
                {
                    asymmetric &= !(1 << step.order);
                } else {
                    valid = false;
                    break;
                }
            }
        }
        if valid {
            existing = existing.union(IdentitySet::singleton(id));
            guesses.push((asymmetric.count_ones(), id, steps));
        }
    }
    let allowed = game.players[search.target].thoughts[focus].possible;
    let cost = if !direct.intersect(allowed).is_empty()
        || paths.iter().any(|(id, _)| allowed.contains(*id))
    {
        0
    } else {
        guesses
            .iter()
            .filter(|(_, id, _)| allowed.contains(*id))
            .map(|(cost, _, _)| *cost)
            .min()
            .unwrap_or(u32::MAX)
    };
    paths.extend(
        guesses
            .into_iter()
            .filter(|(n, _, _)| *n <= cost)
            .map(|(_, id, steps)| (id, steps)),
    );
}

fn clandestine_self(game: &Game, target: usize, focus: usize, path: &[Step]) -> bool {
    let mut external_finesse = false;
    for step in path {
        let in_receiver = game.state.deck[step.order].owner == target;
        if in_receiver
            && matches!(step.kind, Kind::Hidden(_))
            && !external_finesse
            && step.id.rank < 5
            && game.thoughts[focus].possible.contains(Identity {
                rank: step.id.rank + 1,
                ..step.id
            })
        {
            return true;
        }
        external_finesse |= !in_receiver && matches!(step.kind, Kind::Finesse(_) | Kind::Hidden(_));
    }
    false
}

fn receiver_sees_copy(game: &Game, giver: usize, target: usize, focus: usize, id: Identity) -> bool {
    let state = &game.state;
    state.hands.iter().enumerate().any(|(seat, hand)| {
        hand.iter().copied().any(|order| {
            order != focus && game.thoughts[order].touched(state.deck[order].clued)
                && (if seat == target || seat == giver {
                    game.thoughts[order].inferred.only()
                } else {
                    game.players[target].identity(state, order, false, false)
                }) == Some(id)
        })
    })
}

/// A recipient can interpret a visible external finesse followed by blind
/// plays from their own hand. The first finesse determines its Occam cost.
fn receiver_follows_external(
    game: &Game,
    target: usize,
    path: &[Step],
    plain_external: bool,
) -> bool {
    let state = &game.state;
    let first_receiver = path
        .iter()
        .position(|step| state.deck[step.order].owner == target);
    let Some((external, own)) = first_receiver.map(|index| path.split_at(index)) else {
        return false;
    };
    let Some((finesse, layers)) = external.split_last() else {
        return false;
    };
    (plain_external || !layers.is_empty())
        && matches!(finesse.kind, Kind::Finesse(_))
        && layers.iter().all(|step| matches!(step.kind, Kind::Hidden(_)))
        && external.iter().all(|step| {
            let card = &state.deck[step.order];
            card.owner != state.seat && card.identity == Some(step.id)
        })
        && own.iter().all(|step| {
            state.deck[step.order].owner == target && matches!(step.kind, Kind::Finesse(_))
        })
}

/// A playable interpretation needs no blind step. The receiver still rejects
/// a duplicate already supplied by a touched card or a queued ambiguous play.
fn unconnected_playables(game: &Game, giver: usize, target: usize, focus: usize, choices: IdentitySet) -> IdentitySet {
    let state = &game.state;
    choices.iter().filter(|&id| {
        if !state.is_playable(id) { return false; }
        let ignored = game.connections.ignored_orders(state.turn, id) | (1 << focus);
        let queued = playable_connection::visible_at_stacks(game, giver, id, ignored, &state.stacks);
        queued.is_none() && !state.hands.iter().enumerate().any(|(seat, hand)| {
            hand.iter().copied().any(|order| {
                let thought = &game.common.thoughts[order];
                order != focus && thought.touched(state.deck[order].clued)
                    && (if seat == target || seat == giver {
                        thought.inferred.only()
                    } else {
                        game.players[target].identity(state, order, false, false)
                    }) == Some(id)
            })
        })
    }).collect()
}

/// A rank clue cannot focus a rank already supplied by a clued playable
/// after its earlier connections. The reference calls this stacked beyond rank.
fn rank_already_connected(search: &Search<'_>, focus: usize, id: Identity, steps: &[Step]) -> bool {
    let game = search.game;
    let state = &game.state;
    let mut stacks = state.stacks.clone();
    let mut ignored = 1u64 << focus;
    for step in steps {
        let si = state.deck[step.order]
            .identity
            .unwrap_or(step.id)
            .suit_index;
        stacks[usize::from(si)] += 1;
        ignored |= 1u64 << step.order;
    }
    for &order in search.list {
        if state.deck[order].clues.len() == 1 {
            ignored |= 1u64 << order;
        }
    }
    search
        .known_order(id, |o| ignored & (1 << o) == 0)
        .is_some()
        || playable_connection::visible_at_stacks(game, search.giver, id, ignored, &stacks)
            .is_some()
        // The giver can see a prompt following known plays or a finesse
        // outside the receiver's hand. That prompt already supplies this rank.
        || (search.giver == state.seat || search.target == state.seat)
            && !steps.is_empty()
            && steps.iter().all(|step| {
                matches!(step.kind, Kind::Known)
                    || search.target == state.seat && matches!(step.kind, Kind::Playable(_)) && state.deck[step.order].owner != state.seat
                    || matches!(step.kind, Kind::Finesse(_))
                        && state.deck[step.order].owner != search.target
                        && state.deck[step.order].identity == Some(step.id)
            })
            && search
            .through_rank(focus, id, false, None)
            .is_some_and(|path| {
                path.last().is_some_and(|step| {
                    matches!(step.kind, Kind::Prompt)
                        && state.deck[step.order].identity == Some(id)
                        && path[..path.len() - 1]
                            .iter()
                            .map(|s| s.order)
                            .eq(steps.iter().map(|s| s.order))
                })
            })
}

/// A visible direct play may share the clue with a second identity built
/// on known plays or on a visible chain outside the recipient’s hand.
fn direct_alternatives(
    search: &Search<'_>,
    focus: usize,
    actual: Identity,
    clue: Clue,
) -> Vec<(Identity, Vec<Step>)> {
    let game = search.game;
    let state = &game.state;
    game.thoughts[focus]
        .inferred
        .iter()
        .filter_map(|id| {
            if id == actual || state.is_basic_trash(id) || clue.kind == 1 && id.rank != clue.value {
                return None;
            }
            let ordinary = search.path(focus, id).or_else(|| {
                if game.level != 1
                    || clue.kind != 1
                    || search.giver == state.seat
                    || search.target == state.seat
                {
                    return None;
                }
                Search {
                    symmetric: true,
                    ..*search
                }
                .path(focus, id)
                .filter(|path| {
                    path.iter().all(|step| {
                        let card = &state.deck[step.order];
                        matches!(step.kind, Kind::Known | Kind::Playable(_))
                            || card.owner != state.seat
                                && card.owner != search.target
                                && card.identity == Some(step.id)
                    })
                })
            });
            // From the recipient's side an external prompt or finesse can
            // lead to another blind play in their own hand. Its real face
            // cannot rule out that symmetric reading of a direct rank clue.
            let receiver_path = || {
                if clue.kind != 1 || game.level < 2 || search.target == state.seat {
                    return None;
                }
                let receiver = Search {
                    direct: false,
                    receiver_ranks: u8::MAX,
                    ..*search
                };
                let path = receiver.path(focus, id)?;
                // After a hidden prompt on the observer, try that same
                // observer's blind slot before hypothesizing receiver layers.
                if path.iter().any(|step| {
                    state.deck[step.order].owner == state.seat
                        && matches!(step.kind, Kind::HiddenPrompt)
                }) {
                    let through_observer = Search {
                        symmetric: true,
                        receiver_ranks: !(1 << (state.stacks[usize::from(id.suit_index)] + 1)),
                        ..receiver
                    };
                    if through_observer.path(focus, id).is_some_and(|steps| {
                        steps.iter().any(|step| {
                            state.deck[step.order].owner == state.seat
                                && matches!(
                                    step.kind,
                                    Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_)
                                )
                        })
                    }) {
                        return None;
                    }
                }
                // A direct play requires no blind play from the observer.
                // A symmetric reading that adds one to our hand is fake.
                if path.iter().any(|step| {
                    state.deck[step.order].owner == state.seat
                        && matches!(step.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_))
                }) {
                    return None;
                }
                let mut reacting = path
                    .iter()
                    .filter(|s| !matches!(s.kind, Kind::Known | Kind::Playable(_)));
                let first = reacting.next()?;
                (state.deck[first.order].owner != search.target
                    && state.deck[first.order].identity == Some(first.id)
                    && reacting.any(|s| {
                        state.deck[s.order].owner == search.target
                            && matches!(s.kind, Kind::Finesse(_))
                    }))
                .then_some(path)
            };
            let symmetric = receiver_path();
            // A direct focus asks for no blind play from our hand. If the
            // physical alternative relies on one, prefer the equally visible
            // lead followed by a blind play the recipient can supply.
            let steps = visible_bluff(search, focus, id, clue, ordinary.as_deref())
                .or(ordinary)
                .filter(|steps| symmetric.is_none() || !steps.iter().any(|step| {
                    state.deck[step.order].owner == state.seat
                        && state.deck[step.order].identity.is_none()
                        && matches!(step.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_))
                }))
                .or_else(|| symmetric.clone())?;
            let known = steps
                .iter()
                .all(|step| matches!(step.kind, Kind::Known | Kind::Playable(_)));
            let visible_chain = steps.iter().all(|step| {
                let card = &state.deck[step.order];
                // The observer can supply a playable from an already queued
                // slot. Later prompts may still be visible to the recipient.
                if card.owner == state.seat && matches!(step.kind, Kind::Known | Kind::Playable(_))
                {
                    return true;
                }
                (card.owner != state.seat || game.thoughts[step.order].rewind_face.is_some())
                    && (card.owner != search.target
                        || matches!(step.kind, Kind::Known | Kind::Playable(_))
                        // A third seat can see the matching prompt in the
                        // receiver's hand, including on a colour clue.
                        || search.giver != state.seat && search.target != state.seat
                            && matches!(step.kind, Kind::Prompt)
                        || clue.kind == 1 && search.giver != state.seat
                            && matches!(step.kind, Kind::Finesse(_) | Kind::Prompt))
                    && card.identity == Some(step.id)
            });
            let receiver_can_connect = symmetric.is_some_and(|path| {
                path.iter()
                    .map(|s| s.order)
                    .eq(steps.iter().map(|s| s.order))
            });
            if !known && !visible_chain && !receiver_can_connect {
                return None;
            }
            if clue.kind == 1 && rank_already_connected(search, focus, id, &steps) {
                return None;
            }
            if clue.kind == 0 && id.rank < state.max_ranks[id.suit_index as usize] {
                let next = Identity {
                    rank: id.rank + 1,
                    ..id
                };
                if search.path(focus, next).is_some_and(|next_steps| {
                    next_steps.last().is_some_and(|step| {
                        !(matches!(step.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_))
                            || matches!(step.kind, Kind::Prompt)
                                && state.deck[step.order].owner == state.seat
                                && state.deck[step.order].identity.is_none()
                                && steps
                                    .iter()
                                    .any(|earlier| matches!(earlier.kind, Kind::Playable(_))))
                            || state.is_critical(id)
                    })
                }) {
                    return None;
                }
            }
            Some((id, steps))
        })
        .collect()
}

fn layered_playable(game: &Game, step: &Step) -> bool {
    let Kind::Playable(linked) = step.kind else {
        return false;
    };
    let s = &game.state;
    s.hands[s.seat].iter().any(|&order| {
        let t = &game.players[s.seat].thoughts[order];
        linked & (1 << order) != 0
            && !t.inferred.contains(step.id)
            && t.uncertain
            && t.finesse_ids.contains(step.id)
    })
}

/// A colour skips a rank supplied by a known connector. An uncertain
/// queued card that could be layered still leaves that rank on the focus.
fn direct_colour_ranks(
    game: &Game,
    giver: usize,
    clue: Clue,
    actual: Identity,
    direct: IdentitySet,
    alternatives: &[(Identity, Vec<Step>)],
    saved: impl Fn(Identity) -> bool,
) -> IdentitySet {
    if clue.kind != 0 {
        return direct;
    }
    let s = &game.state;
    // A real bluff plays another suit in place of the connecting rank.
    // find_colour_focus omits the direct reading when that rank is critical.
    let critical_bluffs: IdentitySet = alternatives
        .iter()
        .filter_map(|(id, steps)| {
            let rank = s.stacks[usize::from(id.suit_index)] + 1;
            let promised = Identity { rank, ..*id };
            (steps.first().is_some_and(|step| matches!(step.kind, Kind::Bluff(_)))
                && s.is_critical(promised)
                && !saved(promised))
            .then_some(promised)
        })
        .collect();
    let supplied: IdentitySet = alternatives
        .iter()
        .flat_map(|(_, steps)| steps)
        .filter(|step| {
            !saved(step.id)
                && match step.kind {
                    Kind::Known => true,
                    Kind::Prompt => s.deck[step.order].identity == Some(step.id),
                    Kind::Playable(_) => s.is_critical(step.id) || !layered_playable(game, step),
                    _ => false,
                }
        })
        .map(|step| step.id)
        .collect();
    // If even the real face was skipped, find_own_finesses retries the
    // true focus before adding the receiver's symmetric direct readings.
    let supplied = supplied.union(critical_bluffs);
    if giver != s.seat && supplied.contains(actual) {
        direct
    } else {
        direct.subtract(supplied)
    }
}

/// Project only the unknown plays the giver can resolve for the receiver.
fn rank_looks_playable(game: &Game, giver: usize, target: usize, focus: usize, rank: u8) -> bool {
    let state = &game.state;
    let mut stacks = game.common.hypo_stacks.clone();
    for &order in state.hands.iter().flatten() {
        let owner = state.deck[order].owner;
        if game.common.unknown_plays & (1 << order) == 0
            || owner == target
            || owner == giver && game.common.identity(state, order, true, false).is_none()
        {
            continue;
        }
        // A physically unknown draw has no public suit to advance, even
        // when literal clues have reduced its possible faces to one.
        if let Some(face) = state.deck[order].identity.filter(|_| owner != giver) {
            let stack = &mut stacks[usize::from(face.suit_index)];
            *stack = (*stack).max(face.rank);
        }
    }
    game.players[target].thoughts[focus]
        .inferred
        .iter()
        .any(|id| {
            if id.rank != rank || stacks[usize::from(id.suit_index)] + 1 != rank {
                return false;
            }
            let known = state
                .hands
                .iter()
                .flatten()
                .filter(|&&order| {
                    order != focus && game.common.identity(state, order, false, false) == Some(id)
                })
                .count();
            usize::from(state.base_count(id)) + known < usize::from(state.variant.copies(id))
        })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn colour_skips(
    game: &Game,
    giver: usize,
    target: usize,
    clue: Clue,
    list: &[usize],
    focus: usize,
    actual: Identity,
    positional: bool,
) -> bool {
    if clue.kind != 0
        || !game.state.is_playable(actual)
        || actual.rank >= game.state.max_ranks[actual.suit_index as usize]
    {
        return false;
    }
    let search = Search {
        game,
        giver,
        target,
        list,
        direct: true,
        symmetric: false,
        receiver_ranks: 0,
        receiver_layers: false,
    };
    let next = Identity {
        suit_index: actual.suit_index,
        rank: actual.rank + 1,
    };
    search
        .path(focus, next)
        .and_then(|path| path.first().copied())
        .is_some_and(|step| {
            // The receiver also considers an immediate play when their own
            // ambiguous playable could instead connect to the next rank.
            if !positional
                && target == game.state.seat
                && game.state.deck[step.order].owner == target
                && matches!(step.kind, Kind::Playable(_))
                && game.thoughts[step.order].inferred.only() != Some(actual)
                && game.thoughts[focus].inferred.contains(actual)
                && search.known_order(actual, |order| order != focus).is_none()
            {
                return false;
            }
            let became_blind = game.thoughts[step.order].finesse == Some(game.state.turn)
                && !game.state.deck[step.order].clued;
            matches!(step.kind, Kind::Known | Kind::Prompt | Kind::Playable(_)) && !became_blind
                || game.state.is_critical(actual)
        })
}

// A bluff may have a known or playable connection after the first blind card.
fn bluff_playable(search: &Search<'_>, focus: usize, path: &[Step], id: Identity) -> Option<Step> {
    let game = search.game;
    let s = &game.state;
    if let Some(order) = s.hands.iter().flatten().copied().find(|&o| {
        o != focus
            && !path.iter().any(|step| step.order == o)
            && (!search.list.contains(&o) || s.deck[o].clues.len() > 1)
            && search.known(o, id)
    }) {
        return Some(Step {
            order,
            id,
            kind: Kind::Known,
        });
    }
    for (seat, hand) in s.hands.iter().enumerate() {
        if seat == search.giver {
            continue;
        }
        let clued = hand.iter().copied().filter(|&o| {
            o != focus
                && !path.iter().any(|step| step.order == o)
                && (!search.list.contains(&o) || s.deck[o].clues.len() > 1)
                && prompt(game, o, id)
        });
        let linked = clued.clone().fold(0, |mask, o| mask | (1 << o));
        if let Some(order) = clued.clone().find(|&o| {
            s.deck[o].identity == Some(id)
                || seat == s.seat
                    && !game.hypothetical
                    && s.deck[o].identity.is_none()
                    && game.players[seat].thoughts[o].possible.contains(id)
        }) {
            return Some(Step {
                order,
                id,
                kind: Kind::Playable(linked),
            });
        }
    }
    None
}

/// A recipient cannot see which of their clued cards holds a promised rank.
/// The lead can be truthful in its own suit or start a bluff in another suit.
fn linked_bluff_reading(
    game: &Game,
    target: usize,
    path: &[Step],
    focus: Identity,
) -> Option<Vec<Step>> {
    let [lead, next] = path else { return None };
    let Kind::Playable(orders) = next.kind else {
        return None;
    };
    let state = &game.state;
    let start = state.stacks[usize::from(focus.suit_index)] + 1;
    let needed = Identity {
        rank: start + 1,
        ..focus
    };
    if orders.count_ones() < 2
        || state.deck[next.order].owner != target
        || focus.rank != start + 2
        || !game.common.thoughts[next.order].inferred.contains(needed)
    {
        return None;
    }
    let first = Identity {
        rank: start,
        ..focus
    };
    let truthful = state.deck[lead.order].identity == Some(first);
    let kind = if truthful {
        Kind::Prompt
    } else {
        Kind::Playable(orders)
    };
    let lead = if truthful {
        Step {
            id: first,
            kind: Kind::Finesse(IdentitySet::singleton(first)),
            ..*lead
        }
    } else {
        *lead
    };
    Some(vec![
        lead,
        Step {
            order: next.order,
            id: needed,
            kind,
        },
    ])
}

fn visible_bluff(
    search: &Search<'_>,
    focus: usize,
    actual: Identity,
    clue: Clue,
    ordinary: Option<&[Step]>,
) -> Option<Vec<Step>> {
    let game = search.game;
    let s = &game.state;
    let next = s.next_player(search.giver);
    if game.level < 11 || next == search.target && (clue.kind == 0 || search.direct) {
        return None;
    }
    let missing = s.stacks[actual.suit_index as usize] + 1;
    let critical_four = actual.rank == 4
        && clue.kind == 0
        && s.deck[focus].clues.len() == 1
        && s.is_critical(actual);
    let intermediate = actual.rank == 3 && game.level >= 13 || critical_four;
    if actual.rank <= missing {
        return None;
    }
    let order = s.hands[next]
        .iter()
        .copied()
        .find(|&o| !game.thoughts[o].touched(s.deck[o].clued))?;
    let needed = Identity {
        suit_index: actual.suit_index,
        rank: missing,
    };
    // Symmetric connections are searched one identity at a time. An
    // earlier refusal on another suit does not remove this first slot.
    let ignored = if search.symmetric {
        game.connections.ignored_orders(s.turn, needed)
    } else {
        game.connections.ignored_first_slots(s)
    };
    if search.non_prompt_copy(focus, needed, ignored)
        || s.hands[next]
            .iter()
            .copied()
            .find(|&o| {
                o != focus
                    && ignored & (1 << o) == 0
                    && !(search.list.contains(&o) && s.deck[o].clues.len() == 1)
                    && prompt(game, o, needed)
            })
            .is_some_and(|o| {
                s.deck[o].identity.is_some() && !search.rainbow_mismatch(focus, o, needed)
            })
    {
        return None;
    }
    // A bystander can be the blind player. A newly colour-clued critical
    // four can terminate an intermediate bluff immediately, even when the
    // same slot could truthfully start a longer chain in that suit.
    if game.level >= 13
        && critical_four
        && next == s.seat
        && !game.hypothetical
        && s.deck[order].identity.is_none()
        && ignored & (1 << order) == 0
        && ordinary.is_some_and(|path| {
            path.first().is_some_and(|step| {
                step.order == order && matches!(step.kind, Kind::Finesse(_) | Kind::Bluff(_))
            })
        })
    {
        let ids = search.bluffable_from(focus, game.thoughts[order].inferred);
        if !ids.is_empty() {
            return Some(vec![Step {
                order,
                id: needed,
                kind: Kind::Bluff(ids),
            }]);
        }
    }
    if intermediate
        && clue.kind == 1
        && actual.rank == clue.value
        && next == s.seat
        && !search.direct
        && missing + 2 == actual.rank
        && game.connections.ignored_orders(s.turn, needed) & (1 << order) == 0
        && s.deck[order]
            .identity
            .is_none_or(|face| s.is_playable(face))
        && (search.target == s.seat || !game.thoughts[order].rewind_face.is_some_and(|face|
            face.rank < 5 && game.thoughts[focus].possible.contains(Identity { rank: face.rank + 1, ..face })))
        && ordinary.is_none_or(|path| {
            path.first().is_some_and(|step| {
                step.order == order
                    && matches!(step.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_))
            }) && path
                .iter()
                .skip(1)
                .any(|step| matches!(step.kind, Kind::Finesse(_))
                    && (search.target == s.seat || game.thoughts[order].rewind_face != Some(needed)
                        || s.deck[step.order].owner == s.seat))
        })
    {
        // The intermediate rank bluff stops before a second blind play.
        // Its first play can be any eligible common identity, even when a
        // later reveal allows the observer to reconstruct the physical face.
        let ids = search.bluffable_from(focus, game.thoughts[order].inferred);
        if !ids.is_empty() {
            return Some(vec![Step {
                order,
                id: needed,
                kind: Kind::Bluff(ids),
            }]);
        }
    }
    let Some(blind) = s.deck[order].identity else {
        // A bystander can be the bluff seat. Their private view can rule out
        // the truthful connector while retaining other playable identities.
        if next != s.seat
            || game.hypothetical
            || ordinary.is_some_and(|path| {
                path.first()
                    .is_none_or(|step| step.order != order || step.accepts(needed))
            })
            || game.players[s.seat].thoughts[order]
                .possible
                .contains(needed)
            || ignored & (1 << order) != 0
        {
            return None;
        }
        let ids = search.own_bluffable(focus, order);
        if ids.is_empty() {
            return None;
        }
        let mut path = vec![Step {
            order,
            id: needed,
            kind: Kind::Bluff(ids),
        }];
        for rank in missing + 1..actual.rank {
            path.push(bluff_playable(
                search,
                focus,
                &path,
                Identity { rank, ..actual },
            )?);
        }
        return Some(path);
    };
    let successor = Identity {
        suit_index: blind.suit_index,
        rank: blind.rank + 1,
    };
    if ignored & (1 << order) != 0
        || blind == needed
        || !s.is_playable(blind)
        || ordinary.and_then(|path| path.first()).is_some_and(|step| {
            step.order != order
                && (matches!(step.kind, Kind::Known) || s.deck[step.order].identity.is_some_and(|face|
                    !search.symmetric || !intermediate || step.accepts(face)))
        })
        || (blind.rank < 5
            && !(clue.kind == 1 && clue.value != successor.rank)
            && game.thoughts[focus].possible.contains(successor))
        || s.hands[next].iter().any(|&o| {
            // A gentleman's discard can also be the first card of a layer.
            // That player cannot distinguish a new bluff on the same truth.
            let card = &game.players[next].thoughts[o];
            (card.finesse.is_some() || card.gd) && card.possible.contains(needed)
        })
        || s.hands.iter().enumerate().any(|(seat, hand)| {
            seat != search.giver
                && hand.iter().copied().any(|o| {
                    o != order
                        && game.thoughts[o].touched(s.deck[o].clued)
                        && s.deck[o].identity == Some(blind)
                        && !(search.list.contains(&o) && s.deck[o].clues.len() == 1)
                })
        })
    {
        return None;
    }
    if search.giver == s.seat && search.giver_likely_has(blind) {
        return None;
    }
    let mut path = vec![Step {
        order,
        id: blind,
        kind: Kind::Bluff(IdentitySet::singleton(blind)),
    }];
    let intermediate_colour = clue.kind == 0 && (actual.rank == missing + 2 || game.level >= 13 && critical_four);
    // A receiver can interpret a single visible blind play as the complete
    // connection to a rank-three intermediate bluff in a different suit.
    let intermediate_rank = clue.kind == 1 && actual.rank == 3 && clue.value == actual.rank
        && (search.target == s.seat || search.symmetric) && !game.hypothetical && actual.rank == missing + 2;
    if !(intermediate && (intermediate_colour || intermediate_rank)) {
        for rank in missing + 1..actual.rank {
            let id = Identity { rank, ..actual };
            path.push(bluff_playable(search, focus, &path, id)?);
        }
    }
    Some(path)
}

/// A bluff is playable immediately and in the common projected stacks. An
/// identity already supplied by an earlier clued play cannot be the bluff.
fn bluff_inferences(game: &Game, order: usize) -> IdentitySet {
    let state = &game.state;
    let included = game.common.hypo_plays & (1 << order) != 0;
    game.thoughts[order]
        .inferred
        .iter()
        .filter(|&id| {
            state.is_playable(id)
                && (game.common.hypo_stacks[usize::from(id.suit_index)] < id.rank || included)
                && !super::chop_moves::trash_identity(game, order, id)
        })
        .collect()
}

/// A receiver cannot play a self-bluff immediately if an equally simple
/// interpretation requires a known card to be played first.
fn bluff_needs_delay(search: &Search<'_>, focus: usize, actual: Identity, step: Step) -> bool {
    let game = search.game;
    let s = &game.state;
    let receiver = Search {
        direct: false,
        receiver_ranks: u8::MAX,
        symmetric: true,
        ..*search
    };
    game.thoughts[focus].inferred.iter().any(|id| {
        if id.suit_index == actual.suit_index || s.is_basic_trash(id) {
            return false;
        }
        if super::play_order::saved_elsewhere(game, &game.common, id, focus) {
            return false;
        }
        receiver.path(focus, id).is_some_and(|truth| {
            let first_unknown = truth
                .iter()
                .position(|s| !matches!(s.kind, Kind::Known | Kind::Playable(_)));
            let Some(first) = first_unknown.filter(|&index| index > 0) else {
                return false;
            };
            truth[first].order == step.order
                && truth[first..]
                    .iter()
                    .filter(|s| !matches!(s.kind, Kind::Known | Kind::Playable(_)))
                    .count()
                    == 1
        })
    })
}

/// A level-fourteen trash finesse uses the first intervening play to show
/// that the directly touched cards need not be useful. Later reverse blind
/// plays can themselves be the trash identities of the focus.
fn trash_finesse(
    game: &Game,
    giver: usize,
    target: usize,
    focus: usize,
    steps: &[Step],
) -> IdentitySet {
    let none = IdentitySet(0);
    let s = &game.state;
    if game.level < 14
        || !steps
            .iter()
            .any(|s| matches!(s.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_)))
        || steps
            .iter()
            .find(|step| !matches!(step.kind, Kind::Known | Kind::Playable(_)))
            .is_none_or(|step| s.deck[step.order].owner == target)
    {
        return none;
    }
    let possible = game.thoughts[focus].possible;
    let clue = s.deck[focus].clues.last().map(|record| record.clue);
    let useful: IdentitySet = possible
        .iter()
        .filter(|id| clue.is_some_and(|c| (c.kind != 1 || c.value == id.rank) && c.matches_in(s.variant, *id)))
        .filter(|&id| !super::chop_moves::trash_identity(game, focus, id))
        .collect();
    let remaining_copies = |ids: IdentitySet| {
        ids.iter()
            .map(|id| {
                usize::from(
                    s.variant.copies(id)
                        - s.discard_stacks[id.suit_index as usize][id.rank as usize - 1],
                )
            })
            .sum::<usize>()
    };
    let possibly_ours = |id| {
        giver != s.seat
            && target != s.seat
            && s.hands[s.seat]
                .iter()
                .any(|&o| game.players[s.seat].thoughts[o].possible.contains(id))
    };
    if useful.is_empty()
        || remaining_copies(useful) == 1
            && useful.only().is_some_and(|id| {
                !game.players[target].thoughts[focus].possible.contains(id) || possibly_ours(id)
            })
    {
        return none;
    }
    let mut previous = giver;
    let mut prefix = 0;
    for step in steps {
        let seat = s.deck[step.order].owner;
        let distance = |p: usize| (p + s.player_count() - previous) % s.player_count();
        if seat == previous
            || distance(seat) > distance(target)
            || s.hands[seat]
                .iter()
                .any(|&o| game.thoughts[o].finesse.is_some())
        {
            break;
        }
        prefix += 1;
        previous = seat;
    }
    let reverse: IdentitySet = if s.in_endgame() {
        none
    } else {
        steps[prefix..]
            .iter()
            .filter(|step| matches!(step.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_)))
            .flat_map(|step| step.identities().iter())
            .collect()
    };
    let trash: IdentitySet = possible
        .iter()
        .filter(|&id| s.is_basic_trash(id) || reverse.contains(id))
        .collect();
    if trash.is_empty() {
        return none;
    }
    let no_connection = !possible.iter().any(|id| {
        if s.is_basic_trash(id) {
            return false;
        }
        if prefix == 0 {
            return true;
        }
        let last = steps[prefix - 1];
        let at_or_below = |face: Identity| face.suit_index == id.suit_index && face.rank >= id.rank;
        let identities = last.identities();
        if matches!(steps[0].kind, Kind::Bluff(_)) {
            !s.is_playable(id) && !identities.iter().all(at_or_below)
        } else {
            identities.iter().any(|face| face.suit_index == id.suit_index && face.rank < id.rank)
        }
    });
    let maybe_playable: IdentitySet = game.thoughts[focus]
        .inferred
        .iter()
        .filter(|id| !trash.contains(*id) && !steps.iter().any(|step| step.identities().only() == Some(*id)))
        .collect();
    let only_unseen =
        remaining_copies(maybe_playable) == 1 && maybe_playable.only().is_some_and(possibly_ours);
    if !no_connection && trash != possible && !only_unseen {
        return none;
    }
    trash
}

fn mark_trash_finesse(game: &mut Game, focus: usize, list: &[usize]) {
    game.thoughts[focus].trash = true;
    for &order in list {
        if order == focus || game.state.deck[order].clues.len() != 1 {
            continue;
        }
        let card = &mut game.thoughts[order];
        card.inferred = card
            .possible
            .iter()
            .filter(|&id| game.state.is_basic_trash(id))
            .collect();
        card.trash = true;
    }
}

fn mark_trash_chop(game: &mut Game, target: usize, list: &[usize]) {
    let s = &game.state;
    if let Some(oldest) = s.hands[target]
        .iter()
        .rposition(|o| list.contains(o) && s.deck[*o].clues.len() == 1)
    {
        let saved = s.hands[target][oldest + 1..]
            .iter()
            .copied()
            .filter(|&o| !s.deck[o].clued && !game.thoughts[o].chop_moved)
            .collect();
        super::chop_moves::ChopMove::Clue {
            saved,
            trash: vec![],
        }
        .apply(game);
    }
}

fn visible_focus(
    game: &Game,
    target: usize,
    focus: usize,
    direct: IdentitySet,
) -> Option<Identity> {
    game.state.deck[focus].identity.filter(|&face| {
        target != game.state.seat
            || direct.contains(face)
            || game.thoughts[focus].rewind_face.is_some()
    })
}

/// A rank clue can extend past its printed rank when another player's blind
/// slot contains that rank. The focus is then allowed to be a spent identity.
fn clued_trash_finesse(
    game: &mut Game,
    giver: usize,
    target: usize,
    clue: Clue,
    list: &[usize],
    (focus, chop): (usize, bool),
    direct: IdentitySet,
) -> Option<IdentitySet> {
    let actual = visible_focus(game, target, focus, direct);
    let state = &game.state;
    if game.level < 14
        || state.deck[focus]
            .clues
            .last()
            .is_none_or(|c| c.turn != state.turn)
    {
        return None;
    }
    let possible = game.thoughts[focus].possible;
    if !possible.iter().any(|id| state.is_basic_trash(id)) {
        return None;
    }
    let search = Search {
        game,
        giver,
        target,
        list,
        direct: true,
        symmetric: false,
        receiver_ranks: 0,
        receiver_layers: false,
    };
    let mut paths: Vec<_> = possible
        .iter()
        .filter(|id| clue.matches_in(state.variant, *id) && !state.is_basic_trash(*id))
        // find_rank_focus already recorded these as chop saves. It never
        // searches the same identity a second time for a trash finesse.
        .filter(|&id| !(chop && clue.kind == 1 && (id.rank == 2 || state.is_critical(id))))
        .filter_map(|id| {
            let beyond = Identity {
                rank: id.rank + 1,
                ..id
            };
            // Trash finesses can consume the last achievable rank itself.
            let ordinary = search.through_rank(focus, id, true, None);
            if let Some(bluff) = visible_bluff(&search, focus, beyond, clue, ordinary.as_deref()) {
                return Some(bluff);
            }
            let path = ordinary?;
            (path.last().is_some_and(|last| last.id == id)
                && path
                    .iter()
                    .all(|step| state.deck[step.order].identity.is_some()))
            .then_some(path)
        })
        .collect();
    if paths.is_empty()
        && actual.is_some()
        && state.next_player(giver) == state.seat
        && possible
            .iter()
            .all(|id| state.is_playable(id) || state.is_basic_trash(id))
    {
        if let Some(order) = state.hands[state.seat]
            .iter()
            .copied()
            .find(|&o| !game.thoughts[o].touched(state.deck[o].clued))
        {
            if game.connections.ignored_first_slots(state) & (1 << order) != 0 {
                return None;
            }
            let ids: IdentitySet = game.thoughts[order]
                .possible
                .iter()
                .filter(|&id| state.is_playable(id))
                .collect();
            if let Some(id) = ids.iter().next() {
                paths.push(vec![Step {
                    order,
                    id,
                    kind: Kind::Bluff(ids),
                }]);
            }
        }
    }
    let normal_bluff = possible.iter().any(|id| {
        if state.is_basic_trash(id) || !clue.matches_in(state.variant, id) {
            return false;
        }
        let ordinary = search.find_path(focus, id, true, None);
        visible_bluff(&search, focus, id, clue, ordinary.as_deref()).is_some_and(|path| {
            path.first()
                .is_some_and(|step| matches!(step.kind, Kind::Bluff(_)))
        })
    });
    let allows_trash = |path: &[Step]| {
        !normal_bluff
            || !path.first().is_some_and(|step| {
                state.deck[step.order].owner == state.next_player(giver)
                    && matches!(step.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_))
            })
    };
    paths.retain(|p| allows_trash(p));
    // A bystander can be the missing connector when the visible focus is spent.
    // In a colour clue the receiver only needs to see plays through the rank
    // at which at most one copy of any useful matching card remains.
    paths.retain(|path| !trash_finesse(game, giver, target, focus, path).is_empty());
    if paths.is_empty()
        && !game.hypothetical
        && giver != state.seat
        && target != state.seat
        && actual.is_some_and(|id| state.is_basic_trash(id))
        && state.hands[state.seat]
            .iter()
            .any(|&o| !game.thoughts[o].touched(state.deck[o].clued))
    {
        let own_search = Search {
            direct: possible.iter().any(|id| state.is_playable(id)),
            symmetric: false,
            ..search
        };
        for suit in 0..state.stacks.len() {
            if clue.kind == 0 && state.variant.colour_suit_index(clue.value) != Some(suit as u8) {
                continue;
            }
            let rank = if clue.kind == 1 {
                clue.value
            } else {
                let mut copies = [0usize; 6];
                let mut highest = 0;
                for id in possible
                    .iter()
                    .filter(|&id| id.suit_index as usize == suit && !state.is_basic_trash(id))
                {
                    highest = highest.max(id.rank);
                    let remaining = state.variant.copies(id)
                        - state.discard_stacks[suit][usize::from(id.rank - 1)];
                    for count in &mut copies[..usize::from(id.rank)] {
                        *count += usize::from(remaining);
                    }
                }
                highest.min(copies.iter().position(|&n| n <= 1).unwrap() as u8)
            };
            let last = Identity {
                suit_index: suit as u8,
                rank,
            };
            if let Some(path) = own_search.through_rank_mode(focus, last, false, None, true, None) {
                paths.push(path);
            }
        }
    }

    // A colour clue can consume the top playable rank in a connecting bluff.
    // The target still moves its chop when the giver can see that the focus
    // actually holds this final rank and none of the trash readings matches.
    if actual.is_some_and(|id| !state.is_basic_trash(id)) {
        if paths.iter().any(|path| {
            allows_trash(path)
                && path.iter().all(|step| {
                    state.deck[step.order].owner != state.seat
                        || !matches!(step.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_))
                })
                && !trash_finesse(game, giver, target, focus, path).is_empty()
        }) {
            mark_trash_chop(game, target, list);
            return Some(direct);
        }
        return None;
    }
    let mut viable: Vec<_> = paths
        .into_iter()
        .filter_map(|path| {
            if !allows_trash(&path) {
                return None;
            }
            let trash = trash_finesse(game, giver, target, focus, &path);
            (!trash.is_empty() && actual.is_none_or(|id| trash.contains(id)))
                .then_some((path, trash))
        })
        .collect();
    let Some(lowest) = viable
        .iter()
        .map(|(path, _)| complexity(game, state.seat, path))
        .min()
    else {
        return None;
    };
    viable.retain(|(path, _)| complexity(game, state.seat, path) == lowest);
    let public_plays = if actual.is_some() && target != state.seat || target == state.seat && clue.kind == 1 {
        possible
            .iter()
            .filter(|&id| {
                if state.is_basic_trash(id) || state.is_playable(id) {
                    return false;
                }
                search
                    .find_path(focus, id, false, None)
                    .is_some_and(|path| {
                        !path.is_empty()
                            && path
                                .iter()
                                .all(|step| matches!(step.kind, Kind::Known | Kind::Playable(_)))
                    })
            })
            .collect()
    } else {
        IdentitySet(0)
    };
    let combined = viable
        .iter()
        .fold(direct.union(public_plays), |ids, (path, trash)| {
            let mut ids = ids.union(*trash);
            // A colour clue can also be the ordinary play directly following the
            // same connection. It is a symmetric reading for the receiver.
            if clue.kind == 0 {
                if let Some(last) = path
                    .last()
                    .filter(|step| !matches!(step.kind, Kind::Bluff(_)))
                {
                    let next = Identity {
                        rank: last.id.rank + 1,
                        ..last.id
                    };
                    if next.rank <= 5 && possible.contains(next) && !state.is_basic_trash(next) {
                        ids = ids.union(IdentitySet::singleton(next));
                    }
                }
            }
            ids
        });
    mark_trash_finesse(game, focus, list);
    mark_trash_chop(game, target, list);
    let assignment = Assignment {
        giver,
        focus,
        clue,
        ambiguous: combined.len() > 1,
    };
    let mut assigned = 0;
    game.thoughts[focus].inferred = combined.intersect(possible);
    let target_possible = game.players[target].thoughts[focus].possible;
    for (path, trash) in viable {
        for inference in trash.iter() {
            let symmetric = actual.is_some_and(|face| face != inference)
                || !target_possible.contains(inference);
            game.connections.record(
                &game.state,
                focus,
                inference,
                symmetric,
                &path,
                &game.thoughts,
            );
        }
        // Each live interpretation writes the connecting note and pushes the
        // previous status. Revealing the spent focus can then withdraw one
        // interpretation while another still calls the same card to play.
        for _ in trash
            .iter()
            .filter(|&id| actual.is_none_or(|face| face == id) && target_possible.contains(id))
        {
            assignment.apply_path(game, path.iter().copied(), &mut assigned);
            if let Some(first) = path.first().filter(|s| matches!(s.kind, Kind::Bluff(_))) {
                if giver != game.state.seat && game.state.deck[first.order].owner != game.state.seat
                {
                    // A possible bluff on another seat does not make that
                    // card touched or blind-playing. Its order still carries
                    // the bluff flag used by the turn and waiting connections.
                    game.thoughts[first.order].finesse = None;
                }
            }
        }
    }
    Some(combined)
}

pub(super) struct Assignment {
    pub giver: usize,
    pub focus: usize,
    pub clue: Clue,
    pub ambiguous: bool,
}

impl Assignment {
    pub(super) fn apply_path(
        &self,
        game: &mut Game,
        steps: impl IntoIterator<Item = Step>,
        assigned: &mut u64,
    ) {
        let mut stacks = game.common.hypo_stacks.clone();
        let mut orders = 0u64;
        let mut finesse = false;
        for step in steps {
            orders |= 1 << step.order;
            finesse |= matches!(step.kind, Kind::Finesse(_) | Kind::Hidden(_) | Kind::Bluff(_));
            self.apply(game, step, assigned, &stacks);
            if matches!(
                step.kind,
                Kind::Hidden(_) | Kind::HiddenPrompt | Kind::Bluff(_)
            ) {
                if let Some(face) = game.state.deck[step.order].identity {
                    stacks[usize::from(face.suit_index)] = face.rank;
                }
            }
        }
        if finesse {
            while orders != 0 {
                let order = orders.trailing_zeros() as usize;
                game.thoughts[order].finesse_index.get_or_insert(game.state.turn);
                orders &= orders - 1;
            }
        }
    }

    fn apply(&self, game: &mut Game, step: Step, assigned: &mut u64, stacks: &[u8]) {
        let Step { order, id, kind } = step;
        if let Kind::Playable(linked) = kind {
            playable_connection::assign(game, order, id, linked);
            return;
        }
        let state = &game.state;
        let me = &game.players[state.seat];
        let blind = matches!(kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_));
        let hidden = matches!(kind, Kind::Hidden(_) | Kind::HiddenPrompt);
        let doubtful = if state.deck[order].owner == state.seat {
            // find_self_finesse marks the connection certain when the giver
            // or receiver has a visible clued copy of the promised identity.
            let certain = matches!(kind, Kind::Finesse(_))
                && [self.giver, state.deck[self.focus].owner]
                    .iter()
                    .any(|&seat| {
                        state.hands[seat]
                            .iter()
                            .any(|&o| state.deck[o].clued && state.deck[o].identity == Some(id))
                    });
            !certain
                && state.hands[state.seat]
                    .iter()
                    .any(|&o| o != order && me.thoughts[o].possible.contains(id))
                && game.thoughts[order].possible.iter().any(|v| {
                    v.suit_index != id.suit_index
                        && v.rank <= game.common.hypo_stacks[v.suit_index as usize] + 1
                })
        } else {
            let ambiguous = blind && self.ambiguous
                || !blind
                    && me.thoughts[self.focus]
                        .possible
                        .iter()
                        .any(|v| v.suit_index != id.suit_index);
            ambiguous
                && !(state.is_critical(id) && state.deck[self.focus].identity.is_some()
                    || self.clue.kind == 0 && !me.thoughts[self.focus].possible.contains(id))
        };
        if matches!(kind, Kind::Bluff(_)) {
            game.connections.mark_bluff(order);
        }
        let bluff = matches!(kind, Kind::Bluff(_)).then(|| bluff_inferences(game, order));
        let hidden_ids = hidden.then(|| {
            game.thoughts[order]
                .inferred
                .iter()
                .filter(|&v| {
                    let key = usize::from(v.suit_index) * 5 + usize::from(v.rank - 1);
                    (game.common.hypo_orders[key] == Some(order as u8)
                        || stacks[usize::from(v.suit_index)] + 1 == v.rank)
                        && !super::chop_moves::trash_identity(game, order, v)
                })
                .collect()
        });
        let t = &mut game.thoughts[order];
        let ids = if let Some(mask) = bluff.or(hidden_ids) {
            mask
        } else if let Kind::Finesse(ids) = kind {
            ids
        } else {
            IdentitySet::singleton(id)
        };
        t.inferred = if hidden || matches!(kind, Kind::Bluff(_)) {
            ids
        } else if *assigned & (1 << order) != 0 {
            t.inferred.union(ids)
        } else if t.uncertain {
            t.inferred.union(ids.intersect(t.finesse_ids))
        } else {
            ids
        };
        *assigned |= 1 << order;
        // An explicit connection writes a team patch even when the common
        // model already inferred this card from Good Touch. The other views
        // may still hold different inferences until that note is written.
        if !hidden && !matches!(kind, Kind::Bluff(_)) {
            t.connecting_turn = Some(state.turn);
        }
        if blind {
            t.was_chop_moved |= t.chop_moved;
            t.chop_moved = false;
            t.first_touch.get_or_insert((self.giver, state.turn));
            t.mark_finesse(state.turn);
            t.hidden = hidden;
        }
        if !matches!(kind, Kind::Known)
            && self.giver != state.seat
            && doubtful
            && t.rewind_face.is_none()
        {
            t.uncertain = true;
            t.finesse_ids = IdentitySet::all(state.variant)
                .iter()
                .filter(|&v| state.is_playable(v))
                .collect();
        }
        if blind && state.hands[self.giver].iter().any(|&o| {
            game.thoughts[o].finesse.is_some() || game.thoughts[o].called_to_play
        }) {
            if let Some(face) = state.deck[order].identity {
                let prior = &mut game.connections.finesses_while_finessed[self.giver];
                *prior = prior.union(IdentitySet::singleton(face));
            }
        }
    }
}

pub(super) enum Resolution {
    Matched(IdentitySet),
    Conflicting(IdentitySet),
}

#[allow(clippy::too_many_arguments)]
pub fn connected(
    game: &mut Game,
    giver: usize,
    target: usize,
    clue: Clue,
    list: &[usize],
    focus: usize,
    chop: bool,
    direct: IdentitySet,
    saves: IdentitySet,
    positional: bool,
) -> Resolution {
    let possible = super::variant_policy::focus_ids(
        game.state.variant,
        clue,
        positional,
        game.thoughts[focus].possible,
    );
    // A historical draw can have a face in deck_ids after a later reveal.
    // For a clue to ourselves that does not match a direct interpretation,
    // find_own_finesses still considers every possibility in our thoughts.
    let visible = visible_focus(game, target, focus, direct);
    let final_colour = visible.is_some_and(|id| clue.kind == 0 && game.state.is_playable(id)
        && game.state.max_ranks[id.suit_index as usize] == id.rank);
    if game.level >= 14 && (visible.is_none_or(|id| game.state.is_basic_trash(id)) || final_colour) {
        if let Some(ids) = clued_trash_finesse(game, giver, target, clue, list, (focus, chop), direct) {
            return if final_colour { Resolution::Conflicting(ids) } else { Resolution::Matched(ids) };
        }
        if visible.is_some_and(|id| game.state.is_basic_trash(id)) { return Resolution::Matched(direct); }
    }
    let s = &game.state;
    let saved = |id: Identity| saves.contains(id);
    // To the target a colour clue usually looks direct. A rank clue can ask
    // them to self-connect when it neither looks playable nor protects chop.
    let looks_direct = possible.len() > 1
        && (clue.kind == 0
            || positional
            || possible.iter().any(saved)
            || rank_looks_playable(game, giver, target, focus, clue.value));
    let search = Search {
        game,
        giver,
        target,
        list,
        direct: looks_direct,
        symmetric: false,
        receiver_ranks: 0,
        receiver_layers: target == s.seat
            && clue.kind == 1
            && s.hands[target]
                .iter()
                .any(|&o| game.common.thoughts[o].rewind_face.is_some()),
    };
    if let Some(actual) = visible {
        // A colour can touch several suits. A known connector in another
        // suit skips that rank even when the higher card would not be touched.
        let direct = if clue.kind == 0 {
            direct.iter().filter(|&id| {
                id.suit_index == actual.suit_index || saved(id)
                    || clue.matches_in(s.variant, Identity { rank: id.rank + 1, ..id })
                    || !colour_skips(game, giver, target, clue, list, focus, id, positional)
            }).collect()
        } else {
            direct
        };
        // find_rank_focus stops searching after the hinted rank. With a
        // positional clue below the current stack, only its next rank is a
        // direct reading. Our own clue cannot recover a later visible focus
        // by retrying find_own_finesses.
        if positional && clue.kind == 1 && giver == s.seat {
            let next_rank = s.stacks[usize::from(actual.suit_index)] + 1;
            if clue.value < next_rank && actual.rank > next_rank {
                return Resolution::Matched(direct);
            }
        }
        if saved(actual) {
            // A visible chop save may also be read as a play in another suit.
            // Rank saves already included in the direct set need no connector.
            let alternatives = direct_alternatives(&search, focus, actual, clue);
            let direct = direct_colour_ranks(game, giver, clue, actual, direct, &alternatives, saved);
            let mut ids = direct;
            for (id, steps) in alternatives.into_iter().filter(|(id, _)| !saved(*id)) {
                game.connections.note_important(s, focus, &steps);
                ids = ids.union(IdentitySet::singleton(id));
                game.connections
                    .record(s, focus, id, true, &steps, &game.thoughts);
            }
            return Resolution::Matched(ids);
        }
        if s.is_basic_trash(actual) {
            return Resolution::Matched(direct);
        }
        if s.is_playable(actual) {
            // At H14 connecting the last rank leaves no higher playable focus.
            // A visible bluff can therefore invalidate a colour clue to a five.
            if game.level >= 14
                && giver == s.seat
                && clue.kind == 0
                && actual.rank == s.max_ranks[usize::from(actual.suit_index)]
                && s.is_critical(actual)
            {
                let ordinary = search.through_rank(focus, actual, true, None);
                if visible_bluff(
                    &search,
                    focus,
                    Identity {
                        rank: actual.rank + 1,
                        ..actual
                    },
                    clue,
                    ordinary.as_deref(),
                )
                .is_some()
                {
                    return Resolution::Conflicting(
                        direct.subtract(IdentitySet::singleton(actual)),
                    );
                }
            }
            let alternatives = direct_alternatives(&search, focus, actual, clue);
            let direct = direct_colour_ranks(game, giver, clue, actual, direct, &alternatives, saved);
            let mut ids: IdentitySet = alternatives.iter().map(|(id, _)| *id).collect();
            // The receiver also considers chains through our unseen hand.
            // These alternatives are fake when they require additional blind
            // plays, but still matter to the other players' action ordering.
            if giver != s.seat && target != s.seat {
                let sym = Search {
                    symmetric: true,
                    ..search
                };
                let symmetric: Vec<_> = game.thoughts[focus]
                    .inferred.intersect(possible)
                    .iter()
                    .filter(|id| {
                        !(s.is_playable(*id)
                            // A physical interpretation already covers this rank.
                            // A second fake self-finesse cannot keep the focus
                            // waiting after the visible bluff is refused.
                            || direct.iter().any(|face|saved(face) && face.suit_index == id.suit_index && face.rank >= id.rank)
                            || alternatives.iter().any(|(v,_)|v.suit_index==id.suit_index && v.rank>=id.rank)
                            || saved(*id)
                            || s.is_basic_trash(*id)
                            || id.suit_index == actual.suit_index && id.rank <= actual.rank)
                    })
                    .filter_map(|id| {
                        if s.hands.iter().enumerate().any(|(seat, h)| {
                            h.iter().copied().any(|o| {
                                o != focus
                                    && game.thoughts[o].touched(s.deck[o].clued)
                                    && (if seat == target || seat == giver {
                                        game.thoughts[o].inferred.only()
                                    } else {
                                        game.players[target].identity(s, o, false, false)
                                    }) == Some(id)
                            })
                        }) {
                            return None;
                        }
                        // A higher colour interpretation can extend an already
                        // visible finesse. Preserve its first connector when
                        // considering the blind plays that follow it.
                        let prefix = alternatives.iter().find(|(lower, path)| {
                            lower.suit_index == id.suit_index
                                && lower.rank <= id.rank
                                && path.first().is_some_and(|step| {
                                    matches!(step.kind, Kind::Finesse(_))
                                        && s.deck[step.order].identity == Some(step.id)
                                        || matches!(step.kind, Kind::Playable(_))
                                            && s.deck[step.order].owner == s.seat
                                })
                        });
                        let extension = prefix.and_then(|(_, prefix)| {
                            search.path(focus, id).filter(|path| {
                                path.len() >= prefix.len()
                                    && prefix.iter().zip(path).all(|(left, right)| {
                                        left.order == right.order && left.id == right.id
                                    })
                            })
                        });
                        // find_own_finesses rejects a focus already supplied
                        // by a known connecting card, including a clued card
                        // whose lower candidates will have played by this rank.
                        let skip = game.connections.ignored_orders(s.turn, Identity {
                            rank: s.stacks[usize::from(id.suit_index)] + 1, ..id
                        });
                        let known = sym.known_order(id, |o| skip & (1 << o) == 0)
                            .or_else(|| playable_connection::visible_at_stacks(game, giver, id, skip, &s.stacks)
                                .map(|(order, _)| order))
                            .or_else(|| sym.asymmetric_known(id, skip, &s.stacks));
                        if known.is_some_and(|order| order != focus) {
                            return None;
                        }
                        let path = extension.or_else(|| sym.path(focus, id))?;
                        // The observer can supply a prompt without an extra blind
                        // play. Such a symmetric reading belongs in the inference.
                        let first_reacting = path
                            .iter()
                            .find(|step| !matches!(step.kind, Kind::Known | Kind::Playable(_)));
                        if first_reacting.is_some_and(|step| s.deck[step.order].owner == target) {
                            return None;
                        }
                        let own = |step: &&Step| s.deck[step.order].owner == s.seat;
                        let fake = path.iter().filter(own).any(|step| {
                            matches!(step.kind, Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_))
                        });
                        let prompted = path
                            .iter()
                            .filter(own)
                            .any(|step| matches!(step.kind, Kind::Prompt));
                        let already_playing = path.iter().all(|step| matches!(step.kind, Kind::Known | Kind::Playable(_))) && path.iter().filter(own).any(|step| matches!(step.kind, Kind::Playable(_)));
                        (fake || prompted || already_playing).then_some((id, path, fake))
                    })
                    .collect();
                for (id, path, fake) in symmetric {
                    if !fake {
                        ids = ids.union(IdentitySet::singleton(id));
                    }
                    game.connections
                        .record(s, focus, id, true, &path, &game.thoughts);
                }
            }
            // The focus finder gives a chop save precedence over a competing
            // play of the same identity. That save cannot wait on a finesse.
            for (id, steps) in alternatives.into_iter().filter(|(id, _)| !saved(*id)) {
                game.connections.note_important(s, focus, &steps);
                // A layered playable leaves the lower colour rank as a direct
                // reading. Both ranks already occur in the focus possibilities,
                // so their existing play link needs no symmetric wait.
                let direct_play_link = clue.kind == 0
                    && !s.is_critical(actual)
                    && steps
                        .iter()
                        .all(|step| matches!(step.kind, Kind::Known | Kind::Playable(_)))
                    && steps
                        .iter()
                        .any(|step| step.id == actual && layered_playable(game, step));
                if !direct_play_link {
                    game.connections
                        .record(s, focus, id, true, &steps, &game.thoughts);
                }
                for step in steps {
                    if let Kind::Playable(linked) = step.kind {
                        game.common.record_play_link(focus, linked, step.id);
                    }
                }
            }
            // The original symmetric search runs only after a real focus matches.
            // A special rank touched by every colour can then be another direct
            // play for the receiver, even in a suit the giver did not name.
            if clue.kind == 0 && target != s.seat && direct.contains(actual) {
                let outside = game.thoughts[focus].inferred.subtract(possible);
                ids = ids.union(unconnected_playables(game, giver, target, focus, outside));
            }
            return Resolution::Matched(direct.union(ids));
        }
        let ordinary = search.path(focus, actual).or_else(|| {
            // A bystander can see the focus. If its true face has no public
            // route, find_own_finesses also tries a single play from that
            // observer's blind slot, outside the forward level-one search.
            if game.level != 1 || target == s.seat || giver == s.seat || game.hypothetical {
                return None;
            }
            let own = Search {
                symmetric: true,
                ..search
            };
            own.path(focus, actual).filter(|path| {
                path.len() == 1
                    && s.deck[path[0].order].owner == s.seat
                    && matches!(path[0].kind, Kind::Finesse(_))
            })
        });
        let ordinary = ordinary.or_else(|| {
            // When the public route fails, find_own_finesses can still explain
            // a visible focus through a previously clued card in the giver's hand.
            if giver == s.seat || target == s.seat || game.hypothetical { return None; }
            let mut guessed = 0;
            search.find_path(focus, actual, true, Some(&mut guessed))
                .filter(|path| path.iter().all(|step| matches!(step.kind, Kind::Known | Kind::Playable(_))))
        });
        let ordinary = if clue.kind == 1
            && game.level >= 5
            && target != s.seat
            && ordinary.as_ref().is_none_or(|path| {
                path.iter().any(|step| {
                    s.deck[step.order].owner == s.seat && matches!(step.kind, Kind::Finesse(_))
                })
            }) {
            Search {
                receiver_layers: true,
                ..search
            }
            .path(focus, actual)
            .filter(|path| {
                path.iter().any(|step| {
                    s.deck[step.order].owner == target && matches!(step.kind, Kind::Hidden(_))
                }) && !clandestine_self(game, target, focus, path)
            })
            .or(ordinary)
        } else {
            ordinary
        };
        if let Some(path) = visible_bluff(&search, focus, actual, clue, ordinary.as_deref()) {
            if giver == s.seat && target == s.next_player(giver) {
                // On an apparent self-bluff the recipient prefers a truthful
                // chain on their own cards, even when it takes more plays.
                let bluff_cost = complexity(game, target, &path);
                let mut simplest = Vec::new();
                for id in possible.iter().filter(|&id| id != actual) {
                    if let Some(truth) = search.path(focus, id) {
                        let cost = complexity(game, target, &truth);
                        if cost < bluff_cost {
                            simplest.push((cost, id));
                        }
                    }
                }
                if let Some(minimum) = simplest.iter().map(|(cost, _)| *cost).min() {
                    return Resolution::Conflicting(
                        simplest
                            .into_iter()
                            .filter(|(cost, _)| *cost == minimum)
                            .map(|(_, id)| id)
                            .collect(),
                    );
                }
            }
            let step = path[0];
            let self_bluff = giver == s.seat && target == s.next_player(giver);
            let mut possible_focus: IdentitySet = if self_bluff {
                possible
                    .iter()
                    .filter(|&id| {
                        id == actual
                            || direct.contains(id)
                            || visible_bluff(
                                &search,
                                focus,
                                id,
                                clue,
                                search.path(focus, id).as_deref(),
                            )
                            .is_some()
                    })
                    .collect()
            } else {
                possible
                    .iter()
                    .filter(|v| {
                        v.rank > s.stacks[v.suit_index as usize]
                            && v.rank <= actual.rank
                            && !(clue.kind == 0 && *v != actual && s.is_critical(*v) && !saved(*v))
                            && !path[1..].iter().any(|step| step.id == *v)
                    })
                    .collect()
            };
            // A later playable in the recipient's hand may belong to one
            // bluff reading while the same first play completes another.
            // Only publicly supported routes remain possible for the focus.
            let mut shorter_bluffs = Vec::new();
            let mut linked_readings = Vec::new();
            if clue.kind == 1
                && path.len() > 1
                && s.deck[step.order].owner != s.seat
                && path[1..]
                    .iter()
                    .all(|later| matches!(later.kind, Kind::Playable(_) | Kind::Known))
            {
                for id in possible_focus.iter().filter(|id| *id != actual) {
                    if let Some(reading) = linked_bluff_reading(game, target, &path, id) {
                        linked_readings.push((id, reading));
                    }
                    let ordinary = search.path(focus, id);
                    if let Some(alternate) =
                        visible_bluff(&search, focus, id, clue, ordinary.as_deref())
                    {
                        if alternate.len() == 1 && alternate[0].order == step.order {
                            shorter_bluffs.push((id, alternate));
                        }
                    }
                }
                if !shorter_bluffs.is_empty() {
                    let other_routes = direct_alternatives(&search, focus, actual, clue);
                    possible_focus = possible_focus
                        .iter()
                        .filter(|&id| {
                            id == actual
                                || direct.contains(id)
                                || shorter_bluffs
                                    .iter()
                                    .chain(&linked_readings)
                                    .chain(&other_routes)
                                    .any(|(other, _)| *other == id)
                        })
                        .collect();
                }
            }
            if !self_bluff && giver == s.seat && clue.kind == 1 && path.len() == 1 {
                let symmetric = Search { symmetric: true, ..search };
                possible_focus = possible_focus.iter().filter(|&id| {
                    if id == actual || direct.contains(id) { return true; }
                    // If the visible play is truthful in its own suit, the
                    // receiver may supply the next ranks from their blind slots.
                    if id.suit_index == step.id.suit_index && id.rank > step.id.rank {
                        let predecessor = Identity { rank: id.rank - 1, ..id };
                        if symmetric.through_rank_mode(focus, predecessor, false, None, false, Some(step.order)).is_some() {
                            return true;
                        }
                    }
                    let ordinary = symmetric.path(focus, id);
                    visible_bluff(&symmetric, focus, id, clue, ordinary.as_deref())
                        .is_some_and(|candidate| candidate.first().is_some_and(|first| first.order == step.order))
                }).collect();
            }
            let playable = Identity {
                rank: s.stacks[usize::from(actual.suit_index)] + 1,
                ..actual
            };
            let own_critical_bluff = game.level >= 13
                && actual.rank == 4
                && clue.kind == 0
                && s.is_critical(actual)
                && s.deck[focus].clues.len() == 1
                && path.len() == 1
                && s.deck[step.order].owner == s.seat;
            if own_critical_bluff {
                // A truthful blind play supplies the next same-suit rank.
                // A different revealed playable demonstrates a bluff, which
                // can be to the ordinary successor, a three, or the critical four.
                let reading = match s.deck[step.order].identity {
                    None if game.thoughts[step.order].possible.contains(playable) => {
                        possible_focus = direct.union(IdentitySet::singleton(actual));
                        Some(playable.rank..=playable.rank + 1)
                    }
                    Some(face) if face != playable && s.is_playable(face) => {
                        Some(playable.rank + 1..=actual.rank)
                    }
                    _ => None,
                };
                if let Some(ranks) = reading {
                    possible_focus = possible_focus.union(
                        ranks
                            .map(|rank| Identity { rank, ..actual })
                            .filter(|&id| possible.contains(id))
                            .collect(),
                    );
                }
            }
            // Replaying an identified bluff from our own hand exposes its
            // face, but the next slot stays hidden. A reading that requires
            // another blind play from us is a fake symmetric connection.
            if s.deck[step.order].owner == s.seat && game.thoughts[step.order].rewind_face.is_some()
            {
                possible_focus = possible_focus
                    .iter()
                    .filter(|&id| {
                        if id == actual || direct.contains(id) {
                            return true;
                        }
                        let ordinary = search.path(focus, id);
                        visible_bluff(&search, focus, id, clue, ordinary.as_deref()).is_some()
                            || ordinary.as_ref().is_some_and(|steps| {
                                steps
                                    .iter()
                                    .filter(|step| {
                                        s.deck[step.order].owner == s.seat
                                            && matches!(
                                                step.kind,
                                                Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_)
                                            )
                                    })
                                    .count()
                                    <= 1
                            })
                    })
                    .collect();
            }
            // The receiver sees their own later slots as unknown. Even if
            // the first play is correct, they can expect a second truthful
            // blind play of the same suit and interpret the focus differently.
            let mut symmetric_truth = self_bluff && bluff_needs_delay(&search, focus, actual, step);
            if self_bluff {
                for id in possible.iter() {
                    if id.suit_index != step.id.suit_index || possible_focus.contains(id) {
                        continue;
                    }
                    let receiver = Search {
                        receiver_ranks: 1 << step.id.rank,
                        symmetric: true,
                        ..search
                    };
                    let prefers_truth = receiver.path(focus, id).is_some_and(|truth| {
                        truth
                            .first()
                            .is_some_and(|first| first.order == step.order && first.id == step.id)
                            && complexity(game, target, &truth) < complexity(game, target, &path)
                    });
                    if prefers_truth {
                        if game.level >= 13 && id.rank == 3 {
                            // Without a visible follow-up on the same suit,
                            // a high-level 3 can itself be the bluff target.
                            possible_focus = possible_focus.union(IdentitySet::singleton(id));
                        } else {
                            symmetric_truth = true;
                        }
                    }
                }
            }

            // One visible bluff can imply both the ordinary successor and a
            // higher intermediate target without a second blind play.
            if clue.kind == 0 && path.len() == 1 {
                for higher in possible.iter().filter(|v| v.rank > actual.rank) {
                    let alternative = visible_bluff(
                        &search,
                        focus,
                        higher,
                        clue,
                        search.path(focus, higher).as_deref(),
                    );
                    if alternative.is_some_and(|candidate| {
                        candidate.len() == 1 && candidate[0].order == step.order
                    }) {
                        possible_focus = possible_focus.union(IdentitySet::singleton(higher));
                    }
                }
            }
            // The receiver cannot see the focus. The same bluff can lead to
            // a higher rank through additional clued playables at equal cost.
            let mut symmetric = Vec::new();
            if giver != s.seat {
                let mut continuation = path.clone();
                for rank in actual.rank..s.max_ranks[actual.suit_index as usize] {
                    let needed = Identity { rank, ..actual };
                    let Some(step) = bluff_playable(&search, focus, &continuation, needed) else {
                        break;
                    };
                    continuation.push(step);
                    let higher = Identity {
                        rank: rank + 1,
                        ..actual
                    };
                    if possible.contains(higher) {
                        symmetric.push((higher, continuation.clone()));
                    }
                }
            }
            // A colour clue may also promise a different suit through public
            // connectors, independently of the observer's own bluff.
            let mut independent = Vec::new();
            if clue.kind == 0 && s.deck[step.order].owner == s.seat && giver != s.seat {
                for (id, steps) in direct_alternatives(&search, focus, actual, clue) {
                    if id.suit_index == actual.suit_index
                        || !steps.iter().all(|s| {
                            matches!(s.kind, Kind::Known | Kind::Playable(_) | Kind::Prompt)
                        })
                    {
                        continue;
                    }
                    let supplied: IdentitySet = steps.iter().map(|s| s.id).collect();
                    possible_focus = possible_focus
                        .subtract(supplied)
                        .union(IdentitySet::singleton(id));
                    independent.push((id, steps));
                }
            }
            // A truthful prompt can explain another possible focus independently
            // of the bluff. Only its own connector can demonstrate that reading.
            let readings: Vec<_> = possible_focus
                .iter()
                .filter(|&id| !s.is_playable(id))
                .map(|id| {
                    let truth = independent
                        .iter().chain(&shorter_bluffs).chain(&linked_readings)
                        .find(|(alt, _)| *alt == id)
                        .map(|(_, steps)| steps.clone())
                        .or_else(|| {
                            (id != actual && giver == s.seat)
                                .then(|| search.path(focus, id))
                                .flatten()
                                .filter(|steps| {
                                    !steps.is_empty()
                                        && steps.iter().all(|step| {
                                            matches!(
                                                step.kind,
                                                Kind::Known | Kind::Playable(_) | Kind::Prompt
                                            )
                                        })
                                })
                        });
                    (id, truth.unwrap_or_else(|| path.clone()))
                })
                .collect();
            for (_, reading) in &linked_readings {
                for step in &reading[1..] {
                    if let Kind::Playable(orders) = step.kind {
                        game.common.record_play_link(focus, orders, step.id);
                    }
                }
            }
            for (id, reading) in readings {
                game.connections
                    .record(s, focus, id, actual != id, &reading, &game.thoughts);
            }
            for (id, continuation) in symmetric {
                possible_focus = possible_focus.union(IdentitySet::singleton(id));
                game.connections
                    .record(s, focus, id, true, &continuation, &game.thoughts);
                for step in &continuation[path.len()..] {
                    if let Kind::Playable(linked) = step.kind {
                        game.common.record_play_link(focus, linked, step.id);
                    }
                }
            }
            game.connections.mark_bluff(step.order);
            let inferred = bluff_inferences(game, step.order);
            let blind = &mut game.thoughts[step.order];
            blind.inferred = inferred;
            blind.was_chop_moved |= blind.chop_moved;
            blind.chop_moved = false;
            blind.first_touch.get_or_insert((giver, s.turn));
            blind.mark_finesse(s.turn);
            for step in &path[1..] {
                if let Kind::Playable(linked) = step.kind {
                    game.common.record_play_link(focus, linked, step.id);
                    if shorter_bluffs.is_empty() {
                        playable_connection::assign(game, step.order, step.id, linked);
                    }
                }
            }
            return if symmetric_truth {
                Resolution::Conflicting(possible_focus)
            } else {
                Resolution::Matched(possible_focus)
            };
        }
        let Some(steps) = ordinary else {
            return Resolution::Matched(direct);
        };
        if giver == s.seat {
            let passed_rank = match clue.kind {
                1 => rank_already_connected(&search, focus, actual, &steps),
                // The colour search continues through already known copies, up
                // to the last connecting rank. Its focus must be a later rank.
                0 if actual.rank < s.max_ranks[actual.suit_index as usize] => search
                    .known_order(actual, |order| {
                        order != focus && !steps.iter().any(|step| step.order == order)
                    })
                    .is_some_and(|order| {
                        // A card only just identified by this clue cannot move
                        // the focus past its rank while that focus could be it.
                        !list.contains(&order)
                            || s.deck[order].clues.len() > 1
                            || game.thoughts[order].possible.len() == 1
                            || !game.thoughts[focus].inferred.contains(actual)
                    }),
                _ => false,
            };
            if passed_rank {
                return Resolution::Matched(direct);
            }
        }
        // A truthful slot in our hand may still be a bluff to us, including
        // when the clue refocuses a previously touched card.
        let maybe_bluff = search.possibly_bluffed(focus, &steps);
        let actual_complexity = complexity(game, target, &steps);
        if actual_complexity.0 && giver == s.seat {
            let alternatives: Vec<_> = possible
                .iter()
                .filter_map(|id| {
                    let score = if saved(id) || s.is_playable(id) {
                        Some((false, false, 0, 0))
                    } else {
                        let ordinary = search.path(focus, id);
                        visible_bluff(&search, focus, id, clue, ordinary.as_deref())
                            .or(ordinary)
                            .filter(|path| {
                                clue.kind != 1 || !rank_already_connected(&search, focus, id, path)
                            })
                            .map(|path| complexity(game, target, &path))
                    }?;
                    Some((id, score))
                })
                .collect();
            let player_possible = game.players[target].thoughts[focus].possible;
            if let Some(minimum) = alternatives
                .iter()
                .filter(|(id, _)| player_possible.contains(*id))
                .map(|(_, score)| *score)
                .min()
            {
                if minimum < actual_complexity {
                    // A recipient would interpret the simpler external connection.
                    // Such a clue cannot intentionally ask for the self-finesse.
                    return Resolution::Matched(
                        alternatives
                            .into_iter()
                            .filter(|(_, cost)| *cost <= minimum)
                            .map(|(id, _)| id)
                            .collect(),
                    );
                }
            }
        }
        let known_connections = steps
            .iter()
            .all(|step| matches!(step.kind, Kind::Known | Kind::Playable(_)));
        let own_blind = steps
            .iter()
            .filter(|step| {
                matches!(step.kind, Kind::Finesse(_)) && s.deck[step.order].owner == s.seat
            })
            .count();
        let own_prompt = steps
            .iter()
            .any(|step| s.deck[step.order].owner == s.seat && matches!(step.kind, Kind::Prompt));
        // A recipient cannot see the suit of a card they are prompted to
        // play. Include its rank when searching their alternative readings.
        let receiver_ranks = steps
            .iter()
            .filter(|step| {
                s.deck[step.order].owner == target
                    && (matches!(step.kind, Kind::Finesse(_))
                        || giver == s.seat && clue.kind == 1 && matches!(step.kind, Kind::Prompt))
            })
            .fold(0u8, |mask, step| mask | (1 << step.id.rank));
        let external_finesse = steps.iter().any(|step| {
            matches!(step.kind, Kind::Finesse(_))
                && s.deck[step.order].owner != s.seat
                && s.deck[step.order].owner != target
        });
        let mut symmetric: Vec<_> = {
            let can_replay_own_prompts = giver != s.seat
                && known_connections
                && s.hands[s.seat]
                    .iter()
                    .any(|&o| game.thoughts[o].rewind_face.is_some() && s.deck[o].clued);
            let layered_receiver = steps.iter().any(|step| {
                s.deck[step.order].owner == target && matches!(step.kind, Kind::Hidden(_))
            });
            let alternative_search = Search {
                receiver_layers: layered_receiver,
                receiver_ranks,
                ..search
            };
            possible
                .iter()
                .filter(|&id| {
                    (id.suit_index != actual.suit_index || id.rank > actual.rank)
                        && clue.matches_in(s.variant, id)
                })
                .filter_map(|alternative| {
                    let ignored = game.connections.ignored_orders(s.turn, alternative);
                    if alternative_search.known_order(alternative, |o| ignored & (1 << o) == 0)
                        .is_some_and(|o| o != focus) {
                        return None;
                    }
                    let ordinary = alternative_search.path(focus, alternative).or_else(|| {
                        // A bystander who already has a single reverse finesse
                        // on their hand can hold the same rank in another suit.
                        let [lead] = steps.as_slice() else {
                            return None;
                        };
                        if game.level != 1
                            || clue.kind != 1
                            || giver == s.seat
                            || target == s.seat
                            || s.deck[lead.order].owner != s.seat
                            || !matches!(lead.kind, Kind::Finesse(_))
                        {
                            return None;
                        }
                        Search {
                            symmetric: true,
                            ..alternative_search
                        }
                        .path(focus, alternative)
                        .filter(|path| {
                            matches!(path.as_slice(), [step] if step.order == lead.order
                                && matches!(step.kind, Kind::Finesse(_)))
                        })
                    });
                    // A physically possible but clandestine self-finesse is an
                    // illegal interpretation of a rank clue. The receiver
                    // cannot reinterpret its first hidden layer as a one-step
                    // symmetric finesse for the same identity.
                    if clue.kind == 1 && game.level >= 5 {
                        let physical = Search {
                            receiver_ranks: 0,
                            receiver_layers: true,
                            ..search
                        };
                        if let Some(path) = physical.path(focus, alternative) {
                            // find_rank_focus walks visible receiver layers after an
                            // external playable. The direct interpretation retains
                            // this route even when self-finesses are more complex.
                            if target != s.seat && giver != s.seat
                                && game.thoughts[focus].inferred.contains(alternative)
                                && !clandestine_self(game, target, focus, &path)
                                && path.split_first().is_some_and(|(lead, rest)| {
                                    matches!(lead.kind, Kind::Playable(_)) && s.deck[lead.order].owner != target
                                        && rest.iter().any(|step| matches!(step.kind, Kind::Hidden(_)))
                                        && rest.iter().all(|step| s.deck[step.order].owner == target
                                            && s.deck[step.order].identity == Some(step.id))
                                })
                            {
                                return Some((alternative, path));
                            }
                            if clandestine_self(game, target, focus, &path)
                                || path.iter().any(|step| {
                                    s.deck[step.order].owner == target
                                        && matches!(step.kind, Kind::Hidden(_))
                                }) && complexity(game, target, &path) > actual_complexity
                            {
                                return None;
                            }
                        }
                    }
                    // A receiver who sees a bluff on their own first slot
                    // does not also assume a shorter prompt from our hand.
                    let symmetric_search = Search {
                        symmetric: true,
                        ..alternative_search
                    };
                    if clue.kind == 1
                        && ordinary
                            .as_ref()
                            .and_then(|path| path.first())
                            .is_some_and(|step| {
                                s.deck[step.order].owner == s.seat
                                    && matches!(step.kind, Kind::Prompt)
                            })
                        && visible_bluff(
                            &symmetric_search,
                            focus,
                            alternative,
                            clue,
                            ordinary.as_deref(),
                        )
                        .is_some_and(|path| complexity(game, target, &path) > actual_complexity)
                    {
                        return None;
                    }
                    // The same first play can be a truthful finesse in one
                    // suit and a bluff towards another rank the clue touched.
                    if matches!(steps[0].kind, Kind::Finesse(_))
                        && game.thoughts[focus].inferred.contains(alternative)
                    {
                        // A truthful first play from our hand can also be the
                        // entire bluff towards a higher colour-clued card.
                        // The observer cannot disambiguate its physical face.
                        let first = steps[0];
                        if clue.kind == 0
                            && game.level >= 13
                            && alternative.rank == 3
                            && first.id.suit_index == alternative.suit_index
                            && first.id.rank + 2 == alternative.rank
                            && s.deck[first.order].owner == s.seat
                            && s.deck[first.order].identity.is_none()
                            && ordinary.is_none()
                        {
                            let ids = search.own_bluffable(focus, first.order);
                            if !ids.is_empty() {
                                return Some((
                                    alternative,
                                    vec![Step {
                                        kind: Kind::Bluff(ids),
                                        ..first
                                    }],
                                ));
                            }
                        }
                        if let Some(mut bluff) = visible_bluff(
                            &symmetric_search,
                            focus,
                            alternative,
                            clue,
                            ordinary.as_deref(),
                        ) {
                            if bluff[0].order == steps[0].order {
                                let lead = &mut bluff[0];
                                let needed = Identity {
                                    suit_index: alternative.suit_index,
                                    rank: s.stacks[usize::from(alternative.suit_index)] + 1,
                                };
                                let mine = &game.players[s.seat].thoughts[lead.order];
                                // A face exposed later is present in deck_ids during
                                // replay. Until an identify action actually annotated
                                // it, a truthful self-finesse is still available.
                                if s.deck[lead.order].owner == s.seat
                                    && s.deck[lead.order].identity.is_some()
                                    && mine.rewind_face.is_none()
                                    && mine.inferred.contains(needed)
                                    && game.players[s.seat]
                                        .identity(s, lead.order, false, false)
                                        .is_none_or(|id| id == needed)
                                {
                                    lead.id = needed;
                                    lead.kind = Kind::Finesse(IdentitySet::singleton(needed));
                                }
                                return (complexity(game, target, &bluff) <= actual_complexity)
                                    .then_some((alternative, bluff));
                            }
                        }
                    }
                    let physical = if can_replay_own_prompts {
                        let masked = Search {
                            symmetric: true,
                            ..alternative_search
                        }
                        .path(focus, alternative);
                        masked
                            .filter(|steps| {
                                steps
                                    .iter()
                                    .any(|step| matches!(step.kind, Kind::HiddenPrompt))
                            })
                            .or(ordinary)
                    } else {
                        ordinary
                    };
                    let delayed_prompt = || {
                        if !known_connections || clue.kind != 1 {
                            return None;
                        }
                        let receiver = Search {
                            direct: false,
                            symmetric: true,
                            receiver_ranks: u8::MAX,
                            ..alternative_search
                        };
                        let path = receiver.path(focus, alternative)?;
                        let first = path
                            .iter()
                            .find(|step| !matches!(step.kind, Kind::Known | Kind::Playable(_)))?;
                        (s.deck[first.order].owner != target
                            && matches!(first.kind, Kind::Prompt | Kind::HiddenPrompt)
                            && path.iter().any(|step| {
                                s.deck[step.order].owner == target
                                    && matches!(step.kind, Kind::Finesse(_))
                            }))
                        .then_some(path)
                    };
                    // Once the first blind play comes from our seat, the
                    // receiver may supply a later rank from their own hand.
                    // They cannot see its face. Prefer this over a fake route
                    // requiring more blind plays from us than the actual clue.
                    let receiver_follow = || {
                        if own_blind == 0 || !looks_direct && game.level < 2
                            || target == s.seat
                            || giver == s.seat
                            || clue.kind != 1
                        {
                            return None;
                        }
                        let first_rank = s.stacks[usize::from(alternative.suit_index)] + 1;
                        let receiver = Search {
                            direct: false,
                            receiver_ranks: if looks_direct { !(1 << first_rank) } else { 1 },
                            ..alternative_search
                        };
                        let path = receiver.path(focus, alternative)?;
                        (path.first().is_some_and(|step| {
                            step.order == steps[0].order && s.deck[step.order].owner == s.seat
                        }) && path.iter().skip(1).any(|step| {
                            s.deck[step.order].owner == target
                                && matches!(step.kind, Kind::Finesse(_))
                        }))
                        .then_some(path)
                    };
                    let reconsider_receiver = known_connections
                        && game.connections.ignored().iter().any(|&(turn, _, id)| {
                            turn == s.turn && id.suit_index == alternative.suit_index
                        });
                    let plain_external = known_connections || receiver_ranks == 0 && external_finesse;
                    let external_rank = (known_connections || external_finesse)
                        && clue.kind == 1
                        && (giver == s.seat || reconsider_receiver);
                    let receiver_after_external = || {
                        if !external_rank || target == s.seat {
                            return None;
                        }
                        Search {
                            direct: true,
                            receiver_ranks: u8::MAX,
                            ..alternative_search
                        }
                        .path(focus, alternative)
                        .filter(|path| {
                            receiver_follows_external(game, target, path, plain_external)
                        })
                    };
                    // Prefer the actual connecting slots. Assuming a receiver follow-up
                    // first can hide additional blind plays in the observer's hand.
                    // A clued card in the giver's own hand can complete a
                    // symmetric route as a known connector. The receiver can
                    // see that card even when its private notes are ambiguous.
                    let giver_connection = || {
                        if giver == s.seat {
                            return None;
                        }
                        let receiver_prompt = steps.iter().any(|step| {
                            s.deck[step.order].owner == target && matches!(step.kind, Kind::Prompt)
                        });
                        let mut guessed = 0;
                        alternative_search
                            .find_path(focus, alternative, true, Some(&mut guessed))
                            .filter(|path| {
                                // The giver can privately identify a queued play
                                // even when the real route has no receiver prompt.
                                let known_by_giver = target != s.seat && guessed == 0
                                    && path.iter().any(|step| {
                                        s.deck[step.order].owner == giver && matches!(step.kind, Kind::Known)
                                    });
                                (receiver_prompt || known_by_giver)
                                    && path.iter().all(|step| {
                                        matches!(step.kind, Kind::Known | Kind::Playable(_))
                                    })
                            })
                    };
                    // The observing player can supply a real prompt or blind
                    // play. From the recipient's seat their own subsequent
                    // unknown slot is also available on a different suit.
                    let bystander_follow = || {
                        if giver == s.seat
                            || target == s.seat
                            || clue.kind != 1
                            || own_blind == 0 && !own_prompt
                        {
                            return None;
                        }
                        let receiver = Search {
                            direct: false,
                            receiver_ranks: 1,
                            receiver_layers: true,
                            ..alternative_search
                        };
                        receiver.path(focus, alternative).filter(|path| {
                            let leading = path
                                .iter()
                                .find(|step| !matches!(step.kind, Kind::Known | Kind::Playable(_)));
                            leading.is_some_and(|step| {
                                s.deck[step.order].owner != target
                                    && (s.deck[step.order].identity == Some(step.id)
                                        || s.deck[step.order].owner == s.seat
                                            && matches!(step.kind, Kind::Prompt))
                            }) && path.iter().any(|step| {
                                s.deck[step.order].owner == target
                                    && matches!(step.kind, Kind::Finesse(_))
                            }) && path
                                .iter()
                                .filter(|step| {
                                    s.deck[step.order].owner == s.seat
                                        && matches!(step.kind, Kind::Finesse(_) | Kind::Hidden(_))
                                })
                                .count()
                                <= own_blind
                        })
                    };
                    let bystander_path = bystander_follow();
                    let path = bystander_path
                        .clone()
                        .or(physical)
                        .or_else(giver_connection)
                        .or_else(receiver_follow)
                        .or_else(delayed_prompt)
                        .or_else(receiver_after_external)?;
                    // A shorter reading through an assumed prompt on us is
                    // subsumed by a higher direct possibility in that suit.
                    if direct.iter().any(|id| {
                        id.suit_index == alternative.suit_index && id.rank >= alternative.rank
                    }) && path.iter().any(|step| {
                        s.deck[step.order].owner == s.seat
                            && s.deck[step.order].identity.is_none()
                            && matches!(step.kind, Kind::Prompt | Kind::HiddenPrompt)
                    }) {
                        return None;
                    }
                    if clue.kind == 1
                        && rank_already_connected(&alternative_search, focus, alternative, &path)
                    {
                        return None;
                    }
                    // Extending the same suit must not assume a second
                    // unknown copy of the visible focus in our clued hand.
                    if path.iter().any(|step| {
                        step.id == actual
                            && s.deck[step.order].owner == s.seat
                            && s.deck[step.order].identity.is_none()
                            && (matches!(step.kind, Kind::Playable(_)) || matches!(step.kind, Kind::Prompt) && prompt(game, step.order, step.id))
                    }) {
                        return None;
                    }
                    let blind_steps = path
                        .iter()
                        .filter(|step| {
                            matches!(step.kind, Kind::Finesse(_) | Kind::Hidden(_))
                                && s.deck[step.order].owner == s.seat
                        })
                        .count();
                    // A known connector in a different suit remains a
                    // symmetric reading of an external finesse.
                    if layered_receiver && !actual_complexity.0 && complexity(game, target, &path).0
                    {
                        return None;
                    }
                    let known_path = path
                        .iter()
                        .all(|step| matches!(step.kind, Kind::Known | Kind::Playable(_)))
                        && (known_connections
                            || game.thoughts[focus].inferred.contains(alternative)
                                && !super::play_order::saved_elsewhere(
                                    game,
                                    &game.common,
                                    alternative,
                                    focus,
                                ));
                    // The initial playable can belong to us; a subsequent
                    // finesse on a visible card outside the target's hand
                    // is still an ordinary connection from the giver's view.
                    let shared_playable =
                        steps
                            .first()
                            .zip(path.first())
                            .is_some_and(|(real, alternative)| {
                                real.order == alternative.order
                                    && matches!(alternative.kind, Kind::Playable(_))
                            });
                    let visible_prompt =
                        clue.kind == 1 && path.iter().any(|step| matches!(step.kind, Kind::Prompt));
                    // A colour clue can stop at an optional finesse or run
                    // past it to a higher rank. Every visible external play
                    // along that route is available to the first search.
                    let colour_extension = clue.kind == 0
                        && alternative.suit_index == actual.suit_index
                        && !s.is_critical(actual)
                        && steps.len() < path.len()
                        && steps
                            .iter()
                            .zip(&path)
                            .all(|(a, b)| a.order == b.order && a.id == b.id)
                        && path[steps.len()..].iter().find(|step| !matches!(step.kind, Kind::Hidden(_) | Kind::HiddenPrompt)).is_some_and(|step| {
                            step.id == actual && matches!(step.kind, Kind::Finesse(_))
                        });
                    let external_chain = (known_connections && shared_playable
                        || own_blind > 0 && clue.kind == 1 && path.first().is_some_and(|step| matches!(step.kind, Kind::Playable(_)))
                        || clue.kind == 1
                            && game.thoughts[focus].inferred.contains(alternative)
                            && steps.iter().any(|step| {
                                let owner = s.deck[step.order].owner;
                                owner != target
                                    && owner != s.seat
                                    && matches!(step.kind, Kind::Finesse(_) | Kind::Prompt)
                            })
                        || visible_prompt
                        || colour_extension)
                        && path.iter().all(|step| {
                            matches!(step.kind, Kind::Known | Kind::Playable(_))
                                || colour_extension
                                    && s.deck[step.order].owner == s.seat
                                    && matches!(step.kind, Kind::Prompt)
                                || s.deck[step.order].owner != s.seat
                                    && (s.deck[step.order].owner != target
                                        || clue.kind == 1 && giver != s.seat && target != s.seat && own_blind == 0)
                                    && s.deck[step.order].identity == Some(step.id)
                        });
                    let external_prompt = external_finesse
                        && (clue.kind == 1
                            || path.iter().any(|step| {
                                s.deck[step.order].owner != s.seat
                                    && matches!(step.kind, Kind::Prompt)
                            }))
                        && path.iter().any(|step| {
                            s.deck[step.order].owner == s.seat && matches!(step.kind, Kind::Prompt)
                        });
                    // A prompt in the observer's clued hand can explain
                    // an alternative focus as cheaply as the real prompt
                    // the target must supply from their own hand.
                    let receiver_prompt = clue.kind == 1
                        && steps.iter().any(|step| {
                            s.deck[step.order].owner == target && matches!(step.kind, Kind::Prompt)
                        });
                    let prompted_path = (known_connections
                        || own_blind > 0
                        || external_prompt
                        || receiver_prompt
                        || external_finesse
                            && path.iter().all(|step| {
                                s.deck[step.order].owner == s.seat
                                    && matches!(step.kind, Kind::Prompt)
                            }))
                        && (giver != s.seat
                            || path.iter().any(|step| {
                                s.deck[step.order].owner == target
                                    && matches!(step.kind, Kind::Finesse(_))
                            }))
                        && blind_steps == 0
                        && path
                            .iter()
                            .any(|step| matches!(step.kind, Kind::Prompt | Kind::HiddenPrompt))
                        && complexity(game, target, &path) <= actual_complexity;
                    let receiver_alternative = receiver_ranks != 0
                        && blind_steps <= own_blind
                        && complexity(game, target, &path) <= actual_complexity;
                    // A playable from our hidden hand may supply one suit on
                    // the visible route and another before a receiver finesse.
                    let receiver_follows_play = clue.kind == 1
                        && giver != s.seat
                        && target != s.seat
                        && known_connections
                        && path.split_first().is_some_and(|(first, rest)| {
                            s.deck[first.order].owner == s.seat
                                && matches!(first.kind, Kind::Playable(_))
                                && rest.iter().any(|step| {
                                    s.deck[step.order].owner == target
                                        && matches!(step.kind, Kind::Finesse(_))
                                })
                                && rest
                                    .iter()
                                    .all(|step| s.deck[step.order].identity == Some(step.id))
                        });
                    (own_prompt
                        && blind_steps == 0
                        && complexity(game, target, &path) <= actual_complexity
                        || receiver_alternative
                        || bystander_path.is_some()
                        || external_rank
                            && receiver_follows_external(game, target, &path, plain_external)
                        || receiver_follows_play
                        || prompted_path
                        || external_chain
                        || known_path
                        || blind_steps > 0 && blind_steps <= own_blind)
                        .then_some((alternative, path))
                })
                .collect()
        };
        // A recipient can follow a visible external finesse with the same
        // blind rank they would supply on the actual route. If that first
        // external play makes the symmetric reading simpler, the giver
        // cannot intentionally ask the recipient to start the real route.
        let visible_to_receiver = |id| {
            game.thoughts[focus].inferred.contains(id)
                && game.players[target].thoughts[focus].possible.contains(id)
                && !super::play_order::saved_elsewhere(game, &game.common, id, focus)
                && !receiver_sees_copy(game, giver, target, focus, id)
        };
        let simpler_symmetric = giver == s.seat && actual_complexity.0
            && (symmetric.iter().any(|(id, path)| {
                visible_to_receiver(*id) && receiver_follows_external(game, target, path, true)
            }) || (clue.kind == 1 && possible.iter().any(|id| {
                if id == actual || !visible_to_receiver(id) || !clue.matches_in(s.variant, id) { return false; }
                let receiver = Search { direct: false, receiver_ranks: u8::MAX, receiver_layers: false, ..search };
                receiver.path(focus, id).is_some_and(|path| {
                    path.iter().all(|step| s.deck[step.order].owner == target)
                        && complexity(game, target, &path) < actual_complexity
                })
            })));
        if simpler_symmetric {
            symmetric.clear();
        }
        // A non-self reading eliminates purely symmetric routes starting
        // in the receiver's hand. Keep the original, physically supported
        // focus possibilities, including visible prompts in that hand.
        if actual_complexity.0
            && symmetric
                .iter()
                .any(|(_, path)| !complexity(game, target, path).0)
        {
            symmetric.retain(|(_, path)| {
                !complexity(game, target, path).0
                    || path.iter().all(|step| {
                        !matches!(step.kind, Kind::Finesse(_) | Kind::Prompt)
                            || s.deck[step.order].identity == Some(step.id)
                    })
            });
        }
        // Reconstructing the true visible focus through a card in our hand
        // can leave two real readings: a truthful chain and a one-card bluff.
        let first = steps[0];
        let reactor = s.deck[first.order].owner;
        let extra_bluff = if game.level >= 13
            && giver != s.seat
            && (own_blind > 0 || own_prompt)
            && steps.len() > 1
            && matches!(first.kind, Kind::Finesse(_))
            && game.thoughts[first.order].rewind_face != Some(first.id)
            && (actual.rank == 3
                || actual.rank == 4
                    && clue.kind == 0
                    && s.is_critical(actual)
                    && s.deck[focus].clues.len() == 1)
        {
            let ids = search.bluffable_for(focus, reactor, game.thoughts[first.order].inferred);
            (!ids.is_empty()
                && s.deck[first.order]
                    .identity
                    .is_none_or(|face| ids.contains(face)))
            .then_some(Step {
                kind: Kind::Bluff(ids),
                ..first
            })
        } else {
            None
        };
        let direct = if clue.kind == 0 {
            // Colour clues skip ranks supplied by known connections on both
            // the actual and the symmetric routes. A blind play can be optional.
            let blind_in_our_hand = steps.iter().any(|step| {
                s.deck[step.order].owner == s.seat
                    && s.deck[step.order].identity.is_none()
                    && matches!(step.kind, Kind::Finesse(_))
            });
            direct
                .iter()
                .filter(|&id| {
                    let mut connectors = steps
                        .iter()
                        .chain(symmetric.iter().flat_map(|(_, path)| path));
                    // An unseen finesse makes the true focus indirect. A
                    // symmetric route through our own ambiguous playable
                    // also leaves the directly playable other suit open.
                    let direct_other_suit = blind_in_our_hand
                        && id.suit_index != actual.suit_index
                        && search.known_order(id, |order| order != focus).is_none()
                        && symmetric.iter().any(|(_, path)| {
                            path.iter().any(|step| {
                                step.id == id
                                    && s.deck[step.order].owner == s.seat
                                    && matches!(step.kind, Kind::Playable(_))
                            })
                        });
                    saved(id)
                        || direct_other_suit
                        || !connectors.any(|step| {
                            step.id == id
                                && match step.kind {
                                    Kind::Known => true,
                                    Kind::Prompt => {
                                        id.suit_index == actual.suit_index
                                            || s.deck[step.order].owner != s.seat
                                            || s.deck[step.order].identity.is_some()
                                    }
                                    Kind::Playable(linked) => !s.hands[s.seat].iter().any(|&o| {
                                        let t = &game.players[s.seat].thoughts[o];
                                        // An uncertain playable is layered only if the
                                        // identity would add a new inference to its card.
                                        linked & (1 << o) != 0
                                            && !t.inferred.contains(id)
                                            && t.uncertain
                                            && t.finesse_ids.contains(id)
                                    }),
                                    // The first colour search cannot see the
                                    // face of an ordinary finesse on us. Its
                                    // direct reading survives a later successful
                                    // find_own_finesses for the true visible focus.
                                    Kind::Finesse(_)
                                        if s.deck[step.order].owner == s.seat
                                            && s.deck[step.order].identity.is_none() =>
                                    {
                                        false
                                    }
                                    _ => s.is_critical(id),
                                }
                        })
                })
                .collect()
        } else {
            direct
        };
        // A visible play through a known card can produce a longer route
        // through our hidden slots. Its public waiting connection survives
        // even though the receiver cannot infer the higher focus from it.
        let other_suit_route =
            external_finesse || (known_connections || own_prompt || receiver_ranks != 0) && clue.kind == 1;
        let colour_prompt = clue.kind == 0 && steps.iter().any(|step| matches!(step.kind, Kind::Prompt));
        if game.level >= 2
            && (known_connections || external_finesse || own_blind > 0 || own_prompt || colour_prompt || receiver_ranks != 0)
            && giver != s.seat
            && target != s.seat
        {
            let masked = Search {
                symmetric: true,
                ..search
            };
            // Fake routes that start outside the recipient only enter the
            // symmetric set if a genuine non-self reading exists as well.
            let non_self = !actual_complexity.0 || !direct.is_empty()
                || symmetric.iter().any(|(_, path)| !complexity(game, target, path).0);
            let hypothetical: Vec<_> = game.thoughts[focus]
                .inferred
                .intersect(possible)
                .iter()
                .filter(|id| {
                    !direct.contains(*id)
                        && !symmetric.iter().any(|(accepted, _)| {
                            accepted.suit_index == id.suit_index && accepted.rank >= id.rank
                        })
                })
                .filter(|id| {
                    !s.is_basic_trash(*id)
                        && !saved(*id)
                        && (id.suit_index == actual.suit_index && id.rank > actual.rank
                            || other_suit_route && id.suit_index != actual.suit_index)
                })
                .filter(|&id| !super::play_order::saved_elsewhere(game, &game.common, id, focus))
                .filter(|&id| !receiver_sees_copy(game, giver, target, focus, id))
                .filter_map(|id| {
                    let shared = |path: &[Step]| {
                        path.len() > steps.len()
                            && steps
                                .iter()
                                .zip(path)
                                .all(|(real, alt)| real.order == alt.order && real.id == alt.id)
                    };
                    let path = search
                        .path(focus, id)
                        .filter(|p| {
                            shared(p)
                                || other_suit_route
                                    && id.suit_index != actual.suit_index
                                    && p.iter().any(|step| {
                                        s.deck[step.order].owner == s.seat
                                            && matches!(step.kind, Kind::Finesse(_))
                                    })
                        })
                        .or_else(|| masked.path(focus, id))
                        .or_else(|| {
                            if clue.kind != 1 {
                                return None;
                            }
                            // The receiver may follow our earlier blind play
                            // without seeing the face of their own connector.
                            let next_rank = s.stacks[usize::from(id.suit_index)] + 1;
                            Search {
                                symmetric: true,
                                direct: false,
                                receiver_ranks: !(1 << next_rank),
                                ..search
                            }
                            .path(focus, id)
                        })?;
                    if !non_self && !complexity(game, target, &path).0 {
                        return None;
                    }
                    let shares_prefix = shared(&path);
                    let own_plays = path
                        .iter()
                        .filter(|step| {
                            s.deck[step.order].owner == s.seat
                                && matches!(step.kind, Kind::Finesse(_) | Kind::Hidden(_))
                        })
                        .count();
                    ((shares_prefix || other_suit_route && id.suit_index != actual.suit_index)
                        && own_plays > own_blind)
                        .then_some((id, path))
                })
                .collect();
            for (id, path) in hypothetical {
                game.connections
                    .record(s, focus, id, true, &path, &game.thoughts);
                for step in path {
                    if let Kind::Playable(linked) = step.kind {
                        game.common.record_play_link(focus, linked, step.id);
                    }
                }
            }
        }
        // A colour clue can end just before a noncritical finesse. The hidden
        // layers of this rank belong to its continuation, so the shorter
        // interpretation records only the connections for earlier ranks.
        let mut direct = direct;
        if clue.kind == 0 {
            let mut prefix = 0;
            for (index, step) in steps.iter().enumerate() {
                if matches!(step.kind, Kind::Finesse(_))
                    && step.id.suit_index == actual.suit_index
                    && !s.is_critical(step.id)
                    && possible.contains(step.id)
                {
                    direct = direct.union(IdentitySet::singleton(step.id));
                    // When a bystander must reconstruct the actual focus
                    // through their blind card, find_own_finesses supplies
                    // the shorter readings by slot index, including layers.
                    // The initial physical search's prefixes are superseded.
                    if own_blind == 0 || giver == s.seat || target == s.seat {
                        game.connections.record(
                            s,
                            focus,
                            step.id,
                            true,
                            &steps[..prefix],
                            &game.thoughts,
                        );
                    }
                }
                if !matches!(step.kind, Kind::Hidden(_) | Kind::HiddenPrompt) {
                    prefix = index + 1;
                }
            }
        }
        if let Some(bluff) = extra_bluff {
            game.connections
                .record(s, focus, actual, false, &[bluff], &game.thoughts);
        }
        // A direct reading is a non-self connection. The receiver will not
        // start an alternative by finessing their own hand when it exists.
        if !direct.is_empty() && own_blind > 0 && giver != s.seat && target != s.seat {
            symmetric.retain(|(_, path)| !complexity(game, target, path).0);
        }
        let other_possibilities = symmetric.iter().map(|(id, _)| *id).collect();
        let intermediate_bluff = game.level >= 13
            && actual.rank == 3
            && own_blind > 1
            && s.next_player(giver) == s.seat
            && s.hands[s.seat].iter().any(|&o| {
                !s.deck[o].clued
                    && game.thoughts[o].possible.iter().any(|id| {
                        s.is_playable(id)
                            && !s.deck[focus].possible.contains(Identity {
                                suit_index: id.suit_index,
                                rank: id.rank + 1,
                            })
                    })
            });
        if let Some(bluff) = extra_bluff.filter(|_| intermediate_bluff) {
            // A 3 bluff takes one blind play. Revealing a face incompatible
            // with that bluff later selects the ordinary two-card route.
            let assignment = Assignment {
                giver,
                focus,
                clue,
                ambiguous: true,
            };
            let mut assigned = 0;
            assignment.apply_path(game, [bluff], &mut assigned);
            return Resolution::Matched(direct.union(IdentitySet::singleton(actual)));
        }
        let trash = if steps
            .iter()
            .all(|step| game.state.deck[step.order].identity.is_some())
        {
            trash_finesse(game, giver, target, focus, &steps)
        } else {
            IdentitySet(0)
        };
        if !trash.is_empty() { mark_trash_finesse(game, focus, list); }
        for id in trash.iter().filter(|&id| id != actual) {
            game.connections
                .record(&game.state, focus, id, true, &steps, &game.thoughts);
        }
        game.connections
            .record(&game.state, focus, actual, false, &steps, &game.thoughts);
        for step in steps
            .iter()
            .chain(symmetric.iter().flat_map(|(_, path)| path))
        {
            if let Kind::Playable(linked) = step.kind {
                game.common.record_play_link(focus, linked, step.id);
            }
        }
        // A receiver can imagine false blind connections. Only paths that
        // could actually carry the clue count toward the giver's ambiguity.
        let s = &game.state;
        // A visible focus only reconstructed through our unknown prompt
        // also has the shorter reading before an earlier blind connection.
        // That reading affects the certainty of the reacting player's note.
        let prompt_fallback = own_prompt
            && giver != s.seat
            && target != s.seat
            && steps
                .iter()
                .take_while(|step| {
                    !(s.deck[step.order].owner == s.seat && matches!(step.kind, Kind::Prompt))
                })
                .any(|step| matches!(step.kind, Kind::Finesse(_) | Kind::Hidden(_)));
        let ambiguous = prompt_fallback
            || !direct.subtract(IdentitySet::singleton(actual)).is_empty()
            || symmetric.iter().any(|(_, path)| {
                path.iter().all(|step| {
                    game.state.deck[step.order]
                        .identity
                        .is_none_or(|face| step.accepts(face))
                })
            });
        // A visible focus reached only by assuming a blind card in our hand
        // has shorter non-finesse readings. A prefix can end on the focus
        // while the actual path would ask its owner to play a different slot.
        // Leave those later notes unwritten until the first play resolves it.
        let s = &game.state;
        // A one-card bluff and the ordinary continuation have only
        // their first connector in common. The receiver cannot yet be
        // prompted for the second card.
        let shared_bluff = steps.len() > 1 && matches!(steps[1].kind, Kind::Prompt)
            && s.deck[steps[1].order].owner == target
            && symmetric.iter().any(|(_, path)| matches!(path.as_slice(), [first]
                if matches!(first.kind, Kind::Bluff(_)) && first.order == steps[0].order));
        let mut assign_through = if extra_bluff.is_some() || shared_bluff {
            1
        } else {
            steps.len()
        };
        let layered_receiver = steps
            .iter()
            .any(|step| s.deck[step.order].owner == target && matches!(step.kind, Kind::Hidden(_)))
            && steps.iter().any(|step| {
                s.deck[step.order].owner == s.seat
                    && matches!(step.kind, Kind::Prompt | Kind::Playable(_))
            });
        let mut actual_prefix = None;
        let mut layered_prefixes = IdentitySet(0);
        let prompted_on_us = steps.first().is_some_and(|step| {
            s.deck[step.order].owner == s.seat
                && s.deck[step.order].identity.is_none()
                && matches!(step.kind, Kind::Prompt)
        });
        let unexposed_own_blind = steps.iter().any(|step| s.deck[step.order].owner == s.seat
            && matches!(step.kind, Kind::Finesse(_) | Kind::Hidden(_))
            && game.thoughts[step.order].rewind_face != Some(step.id));
        if (unexposed_own_blind || layered_receiver || prompted_on_us)
            && giver != s.seat
            && target != s.seat
        {
            for (index, step) in steps.iter().enumerate() {
                if !matches!(step.kind, Kind::Finesse(_) | Kind::Hidden(_)) {
                    continue;
                }
                let rank = s.stacks[usize::from(actual.suit_index)] + 1 + index as u8;
                if rank <= 5 && index > 0 {
                    let prefix_id = Identity { rank, ..actual };
                    // Each hidden finesse can terminate the inferred colour
                    // sequence, including two intervening off-suit plays.
                    if clue.kind == 0 && possible.contains(prefix_id) && steps[..index].iter().all(|earlier|
                        s.deck[earlier.order].owner == s.seat && matches!(earlier.kind, Kind::Hidden(_))) {
                        layered_prefixes = layered_prefixes.union(IdentitySet::singleton(prefix_id));
                    }
                    game.connections.record(
                        s,
                        focus,
                        prefix_id,
                        prefix_id != actual,
                        &steps[..index],
                        &game.thoughts,
                    );
                    if prefix_id == actual {
                        actual_prefix = Some(index);
                    }
                    if s.deck[step.order].owner == target {
                        assign_through = assign_through.min(index);
                    }
                }
            }
        }
        for (inference, path) in symmetric {
            // When the same already-playing cards connect both possible
            // suits, find_focus_possible supplies both readings directly.
            // Their prerequisites belong to the play link, not a second wait.
            let shared_playable_path = steps.len() == path.len()
                && steps.iter().zip(&path).all(|(real, other)| {
                    real.order == other.order
                        && matches!(real.kind, Kind::Known | Kind::Playable(_))
                        && matches!(other.kind, Kind::Known | Kind::Playable(_))
                });
            if !shared_playable_path {
                game.connections
                    .record(&game.state, focus, inference, true, &path, &game.thoughts);
            }
        }
        if let Some(order) = maybe_bluff {
            game.connections.mark_bluff(order);
        }
        let mut assigned = 0;
        let assignment = Assignment {
            giver,
            focus,
            clue,
            ambiguous: ambiguous || assign_through < steps.len(),
        };
        // Each interpretation matching the visible focus writes its own
        // notes, up to the first ambiguous receiver slot on either path.
        if let Some(end) = actual_prefix {
            let shared = end.min(assign_through);
            assignment.apply_path(game, steps[..shared].iter().copied(), &mut assigned);
        }
        assignment.apply_path(game, steps.into_iter().take(assign_through), &mut assigned);
        let resolved = direct.union(trash).union(other_possibilities).union(layered_prefixes).union(IdentitySet::singleton(actual));
        return if simpler_symmetric { Resolution::Conflicting(resolved) } else { Resolution::Matched(resolved) };
    }
    let direct = if clue.kind == 0 {
        direct
            .iter()
            .filter(|&id| {
                saved(id) || !colour_skips(game, giver, target, clue, list, focus, id, positional)
            })
            .collect()
    } else {
        direct
    };
    let saved_after = game.players[giver].saved_for_clue(s, focus);
    // When the receiver cannot see the focus, find_own_finesses also tests
    // inferred identities outside the named colour. A currently playable
    // special rank needs no connecting card.
    let mut direct = direct;
    let mut possible = possible;
    if target == s.seat && clue.kind == 0 {
        let outside = game.thoughts[focus].inferred.subtract(possible).subtract(saved_after);
        direct = direct.union(unconnected_playables(game, giver, target, focus, outside));
        possible = possible.union(outside);
    }
    let mut paths: Vec<_> = possible
        .iter()
        .filter(|&id| !saved(id) || !direct.contains(id) && !saved_after.contains(id))
        // A positional rank clue that directly names the next playable
        // rank ends the ordinary search in that suit. On our own focus,
        // supplementary self-finesse readings must meet the pink promise.
        .filter(|id| !(positional && clue.kind == 1 && target == s.seat
            && game.level < 14 && id.rank != clue.value
            && s.stacks[usize::from(id.suit_index)] + 1 == clue.value))
        .filter_map(|id| {
            let ordinary = search.path(focus, id);
            // Once the receiver has to supply a missing connector, Will
            // retries the self-finesse with ignores scoped to this suit.
            // Broad first-slot ignores are only for the initial bluff search.
            let own_finesse = target == s.seat
                && game.level >= 11
                && game.connections.ignored_first_slots(s) != 0
                && ordinary.as_ref().is_none_or(|steps| {
                    steps.iter().any(|step| {
                        s.deck[step.order].owner == s.seat
                            && matches!(step.kind, Kind::Finesse(_) | Kind::Prompt)
                    })
                });
            let path = if own_finesse {
                search.find_path(focus, id, false, None).or(ordinary)
            } else {
                ordinary
            };
            let bluff = visible_bluff(&search, focus, id, clue, path.as_deref());
            bluff.or(path).map(|steps| (id, steps))
        })
        .collect();
    if game.level >= 13 && clue.kind == 1 && clue.value == 3 && target == s.seat {
        let literal = game.thoughts[focus].possible;
        let ordinary: Vec<_> = paths.iter().filter_map(|(id, steps)| {
            if steps.len() != 1 || !matches!(steps[0].kind, Kind::Bluff(_)) { return None; }
            let successor = Identity { rank: s.stacks[usize::from(id.suit_index)] + 2, ..*id };
            (successor != *id && literal.contains(successor) && !paths.iter().any(|(known, _)| *known == successor))
                .then(|| (successor, steps.clone()))
        }).collect();
        paths.extend(ordinary);
    }
    if clue.kind == 1 && target == s.seat {
        // An already identified play followed by a second, clued copy at the
        // hinted rank cannot also promise that rank on our hidden focus.
        paths.retain(|(id, steps)| {
            game.thoughts[focus].inferred.contains(*id) && !saved_after.contains(*id)
                || !steps.iter().all(|step| {
                    matches!(step.kind, Kind::Known | Kind::Playable(_))
                        || matches!(step.kind, Kind::Finesse(_))
                            && s.deck[step.order].owner != target
                            && s.deck[step.order].identity == Some(step.id)
                })
                || !rank_already_connected(&search, focus, *id, steps)
        });
    }
    if clue.kind == 0 {
        paths.retain(|(id, steps)| {
            if id.rank == 5 {
                return true;
            }
            let next = Identity {
                suit_index: id.suit_index,
                rank: id.rank + 1,
            };
            let ordinary = search.path(focus, next);
            let Some(longer) =
                visible_bluff(&search, focus, next, clue, ordinary.as_deref()).or(ordinary)
            else {
                return true;
            };
            let Some(continuation) = longer.get(steps.len()) else {
                return true;
            };
            // A colour clue skips over known plays and prompts. Only a
            // noncritical blind play can be the focus as well as a connection.
            matches!(
                continuation.kind,
                Kind::Finesse(_) | Kind::Bluff(_) | Kind::Hidden(_)
            ) && !s.is_critical(*id)
        });
    }
    if target == s.seat {
        // find_own_finesses expands only the receiver's current inferences.
        // A more economical self-prompt must not displace a finesse for an
        // identity the earlier clues actually permit them to infer.
        paths.retain(|(id, steps)| {
            game.thoughts[focus].inferred.contains(*id) && !saved_after.contains(*id)
                || !steps.iter().any(|step| {
                    s.deck[step.order].owner == s.seat
                        && s.deck[step.order].identity.is_none()
                        && !matches!(step.kind, Kind::Known | Kind::Playable(_))
                })
        });
    }
    add_giver_connections(&search, focus, direct, &mut paths);
    // A visible blind connector can still be ambiguous to its holder
    // when the observer can rule out the more complex focus routes.
    let all_paths: IdentitySet = paths.iter().map(|(id, _)| *id).collect();
    let target_possible = game.players[target].thoughts[focus].possible;
    let minimum = paths
        .iter()
        .filter(|(id, _)| target_possible.contains(*id))
        .map(|(_, steps)| complexity(game, target, steps))
        .chain((!direct.intersect(target_possible).is_empty()).then_some((false, false, 0, 0)))
        .min();
    if let Some(minimum) = minimum {
        // The first physically possible reading sets the maximum complexity.
        // Equal or simpler readings still belong in the public notes, even if
        // the receiver alone can eliminate their identity.
        paths.retain(|(_, steps)| complexity(game, target, steps) <= minimum);
    }
    if target == s.seat && (11..=12).contains(&game.level) {
        let bluff_orders = paths.iter().filter_map(|(_, steps)| steps.first())
            .filter(|step| matches!(step.kind, Kind::Bluff(_)))
            .fold(0u64, |orders, step| orders | (1 << step.order));
        // A shared first blind play may be a bluff. The receiver cannot
        // assume their own blind second card on the competing truthful route.
        paths.retain(|(_, steps)| !matches!(steps.as_slice(), [first, second, ..]
            if bluff_orders & (1 << first.order) != 0 && matches!(first.kind, Kind::Finesse(_))
                && s.deck[second.order].owner == target && matches!(second.kind, Kind::Finesse(_))));
    }
    let connections: IdentitySet = paths.iter().map(|(id, _)| *id).collect();
    // A truthful finesse in the observer's own hand can still be a bluff
    // to the reactor. Preserve this status on the first step of a clue.
    let mut possible_bluffs = 0u64;
    for (_, steps) in &paths {
        let maybe_bluff = search.possibly_bluffed(focus, steps);
        for step in steps {
            if s.deck[step.order].owner != s.seat || !matches!(step.kind, Kind::Finesse(_)) {
                continue;
            }
            let bit = 1u64 << step.order;
            if maybe_bluff == Some(step.order) {
                possible_bluffs |= bit;
            } else {
                possible_bluffs &= !bit;
            }
        }
    }
    for &order in &s.hands[s.seat] {
        if possible_bluffs & (1 << order) != 0 {
            game.connections.mark_bluff(order);
        }
    }
    let mut trash = IdentitySet(0);
    for (_, steps) in &paths {
        let interpretations = trash_finesse(game, giver, target, focus, steps);
        for id in interpretations.iter() {
            game.connections
                .record(&game.state, focus, id, false, steps, &game.thoughts);
        }
        trash = trash.union(interpretations);
    }
    if !trash.is_empty() { mark_trash_finesse(game, focus, list); }
    for (id, steps) in &paths {
        if target != game.state.seat {
            for step in steps {
                if let Kind::Playable(linked) = step.kind {
                    game.common.record_play_link(focus, linked, step.id);
                }
            }
        }
        game.connections.record(
            &game.state,
            focus,
            *id,
            !target_possible.contains(*id),
            steps,
            &game.thoughts,
        );
    }
    // Two equally simple readings can require different cards from the
    // same player after a shared first play. Neither follow-up gets notes
    // until the first action disambiguates which card that player owes.
    let mut next_orders = std::collections::HashMap::<(usize, usize), u64>::new();
    if paths.len() > 1 {
        for (_, path) in &paths {
            for (index, step) in path.iter().enumerate() {
                let next = path.get(index + 1).map_or(focus, |later| later.order);
                let owner = game.state.deck[next].owner;
                *next_orders.entry((step.order, owner)).or_default() |= 1 << next;
            }
        }
    }
    let mut assigned = 0;
    let assignment = Assignment {
        giver,
        focus,
        clue,
        ambiguous: direct.union(all_paths).len() > 1,
    };
    // The basic bluff possibilities are constructed before own-finesse
    // alternatives. The bluff intersects the original playable pool, then
    // the truthful path adds its identities to that same connecting card.
    paths.sort_by_key(|(_, path)| !path.first().is_some_and(|s| matches!(s.kind, Kind::Bluff(_))));
    for (id, steps) in paths {
        // A public focus can retain a reading its receiver has privately
        // ruled out. That reading does not assign notes to connecting cards.
        if !target_possible.contains(id) {
            continue;
        }
        let through = steps
            .windows(2)
            .position(|pair| {
                let key = (pair[0].order, game.state.deck[pair[1].order].owner);
                next_orders
                    .get(&key)
                    .is_some_and(|orders| orders.count_ones() > 1)
            })
            .map_or(steps.len(), |before| before + 1);
        assignment.apply_path(game, steps.into_iter().take(through), &mut assigned);
    }
    Resolution::Matched(direct.union(connections).union(trash))
}

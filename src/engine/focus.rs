//! Basic play connections and rank/colour save ambiguity.
//! Ported from H-Group focus-possible.js and connecting-cards.js.
use super::{beliefs::Game, playable_connection};
use crate::model::{Clue, Identity, IdentitySet};

#[derive(Clone, Copy, Debug)]
pub(super) enum Kind {
    Playable(u64),
    Known,
    Prompt,
    HiddenPrompt,
    Finesse,
    Bluff(IdentitySet),
    Hidden,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Step {
    pub order: usize,
    pub id: Identity,
    pub kind: Kind,
}

impl Step {
    pub fn accepts(self, face: Identity) -> bool {
        match self.kind {
            Kind::Bluff(ids) => ids.contains(face),
            _ => self.id == face,
        }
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
            .filter(|s| own(s) && matches!(s.kind, Kind::Finesse | Kind::Bluff(_) | Kind::Hidden))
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
    let card = &game.state.deck[order];
    let thought = &game.thoughts[order];
    card.clued
        && thought.possible.contains(id)
        && thought.info_lock.is_none_or(|lock| lock.contains(id))
        && thought.inferred.only().is_none_or(|value| value == id)
        && card.clues.iter().any(|history| history.clue.matches(id))
}

struct Search<'a> {
    game: &'a Game,
    giver: usize,
    target: usize,
    list: &'a [usize],
    direct: bool,
    symmetric: bool,
    receiver_ranks: u8,
}

impl Search<'_> {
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
                Kind::Finesse,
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
        let game = self.game;
        let s = &game.state;
        let start = s.stacks[id.suit_index as usize] + 1;
        if id.rank <= start || id.rank > s.max_ranks[id.suit_index as usize] {
            return None;
        }
        let mut steps = vec![];
        let mut used = 1u64 << focus;
        let mut blind = 0;
        let mut path_stacks = s.stacks.clone();
        for rank in start..id.rank {
            let prior_steps = steps.len();
            let needed = Identity {
                suit_index: id.suit_index,
                rank,
            };
            let skip = if game.level >= 11 && rank == start {
                game.connections.ignored_first_slots(s)
            } else {
                game.connections.ignored_orders(s.turn, needed)
            };
            let skip_or_used = skip | used;
            let eligible = |o: usize| {
                skip_or_used & (1 << o) == 0
                    && !(self.list.contains(&o) && s.deck[o].clues.len() == 1)
            };
            // Known connecting plays take precedence over prompting/blind play.
            let known = (0..s.player_count())
                .map(|offset| (self.giver + offset) % s.player_count())
                .find_map(|seat| {
                    let found = s.hands[seat]
                        .iter()
                        .copied()
                        .find(|&o| eligible(o) && self.known(o, needed));
                    // The pinned implementation checks the physical order
                    // for truthiness before considering this hand's match.
                    found.filter(|&order| order != 0)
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
                    if seat == self.target && self.direct {
                        continue;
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
                    if let Some(o) = prompted {
                        if seat == s.seat
                            && (s.deck[focus].identity == Some(needed)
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
                        if !self.symmetric && seat == s.seat && s.deck[o].identity.is_none() {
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
                    if game.level == 1
                        && ((!forward
                            && !(seat == s.seat && (self.symmetric || seat == self.target)))
                            || blind > 0)
                    {
                        continue;
                    }
                    let mut candidates = hand.iter().copied().filter(|&o| {
                        used & (1 << o) == 0 && !game.thoughts[o].touched(s.deck[o].clued)
                    });
                    let order = loop {
                        let Some(o) = candidates.next() else {
                            break None;
                        };
                        if skip & (1 << o) != 0 {
                            break None;
                        }
                        match face_of(o) {
                            Some(face)
                                if s.hands.iter().enumerate().any(|(p, hand)| {
                                    p != self.giver
                                        && hand.iter().copied().any(|other| {
                                            other != o
                                                && (!self.list.contains(&other)
                                                    || s.deck[other].clues.len() > 1)
                                                && s.deck[other].clued
                                                && s.deck[other].identity == Some(face)
                                        })
                                }) =>
                            {
                                break None
                            }
                            Some(face) if face != needed => {
                                // The first pass on the receiver cannot layer a direct clue.
                                if game.level < 5
                                    || seat == self.target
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
                                stacks[usize::from(face.suit_index)] = face.rank;
                                hidden.push(Step {
                                    order: o,
                                    id: face,
                                    kind: Kind::Hidden,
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
                        id: needed,
                        kind: Kind::Finesse,
                    };
                    if receiver_hidden {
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
            let fallback = if self.receiver_ranks & (1 << rank) != 0 {
                receiver_unknown.or(own_unknown)
            } else {
                own_unknown.or(receiver_unknown)
            };
            let step = found.or(fallback)?;
            if matches!(step.kind, Kind::Finesse) {
                blind += 1;
            }
            if game.level == 1
                && matches!(step.kind, Kind::Finesse)
                && s.deck[step.order].owner == s.seat
                && !steps.is_empty()
            {
                return None;
            }
            if matches!(step.kind, Kind::Finesse) {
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
            if id == actual || state.is_basic_trash(id) {
                return None;
            }
            let ordinary = search.path(focus, id);
            let steps = visible_bluff(search, focus, id, clue, ordinary.as_deref()).or(ordinary)?;
            let known = steps
                .iter()
                .all(|step| matches!(step.kind, Kind::Known | Kind::Playable(_)));
            let visible_chain = steps.iter().all(|step| {
                let card = &state.deck[step.order];
                card.owner != state.seat
                    && card.owner != search.target
                    && card.identity == Some(step.id)
            });
            if !known && !visible_chain {
                return None;
            }
            if clue.kind == 1 {
                let mut stacks = state.stacks.clone();
                let mut ignored = 1u64 << focus;
                for step in &steps {
                    let si = state.deck[step.order]
                        .identity
                        .unwrap_or(step.id)
                        .suit_index;
                    stacks[usize::from(si)] += 1;
                    ignored |= 1u64 << step.order;
                }
                for &o in search.list {
                    if state.deck[o].clues.len() == 1 {
                        ignored |= 1u64 << o;
                    }
                }
                if playable_connection::visible_at_stacks(game, search.giver, id, ignored, &stacks)
                    .is_some()
                {
                    return None;
                }
            }
            if clue.kind == 0 && id.rank < state.max_ranks[id.suit_index as usize] {
                let next = Identity {
                    rank: id.rank + 1,
                    ..id
                };
                if search.path(focus, next).is_some_and(|next_steps| {
                    next_steps.last().is_some_and(|step| {
                        !matches!(step.kind, Kind::Finesse | Kind::Bluff(_) | Kind::Hidden)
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

pub(super) fn colour_skips(
    game: &Game,
    giver: usize,
    target: usize,
    clue: Clue,
    list: &[usize],
    focus: usize,
    actual: Identity,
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
    };
    let next = Identity {
        suit_index: actual.suit_index,
        rank: actual.rank + 1,
    };
    search
        .path(focus, next)
        .and_then(|path| path.first().copied())
        .is_some_and(|step| {
            matches!(step.kind, Kind::Known | Kind::Prompt | Kind::Playable(_))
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
    let intermediate = actual.rank == 3 && game.level >= 13
        || actual.rank == 4 && clue.kind == 0 && s.is_critical(actual);
    if actual.rank <= missing {
        return None;
    }
    let order = s.hands[next]
        .iter()
        .copied()
        .find(|&o| !game.thoughts[o].touched(s.deck[o].clued))?;
    let blind = s.deck[order].identity?;
    let needed = Identity {
        suit_index: actual.suit_index,
        rank: missing,
    };
    let successor = Identity {
        suit_index: blind.suit_index,
        rank: blind.rank + 1,
    };
    if game.connections.ignored_first_slots(s) & (1 << order) != 0
        || blind == needed
        || !s.is_playable(blind)
        || ordinary
            .and_then(|path| path.first())
            .is_some_and(|step| step.order != order && s.deck[step.order].identity.is_some())
        || (blind.rank < 5
            && !(clue.kind == 1 && clue.value != successor.rank)
            && game.thoughts[focus].possible.contains(successor))
        || s.hands[next].iter().any(|&o| {
            game.thoughts[o].finesse.is_some()
                && game.players[next].thoughts[o].possible.contains(needed)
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
    if search.giver == s.seat {
        let mut possible_dupes = s.hands[s.seat].iter().copied().filter(|&o| {
            game.thoughts[o].touched(s.deck[o].clued)
                && game.players[s.seat].thoughts[o].inferred.contains(blind)
        });
        if let Some(first) = possible_dupes.next() {
            if game.players[s.seat].thoughts[first].inferred.len() <= 2
                || possible_dupes.next().is_some()
            {
                return None;
            }
        }
    }
    let mut path = vec![Step {
        order,
        id: blind,
        kind: Kind::Bluff(IdentitySet::singleton(blind)),
    }];
    if !(intermediate && clue.kind == 0 && actual.rank == missing + 2) {
        for rank in missing + 1..actual.rank {
            let id = Identity { rank, ..actual };
            path.push(bluff_playable(search, focus, &path, id)?);
        }
    }
    Some(path)
}

/// A level-fourteen trash finesse uses the first intervening play to show
/// that the directly touched cards need not be useful. Later reverse blind
/// plays can themselves be the trash identities of the focus.
fn trash_finesse(
    game: &mut Game,
    giver: usize,
    target: usize,
    list: &[usize],
    focus: usize,
    steps: &[Step],
) -> IdentitySet {
    let none = IdentitySet(0);
    let s = &game.state;
    if game.level < 14
        || !steps
            .iter()
            .any(|s| matches!(s.kind, Kind::Finesse | Kind::Bluff(_) | Kind::Hidden))
        || steps
            .iter()
            .find(|step| !matches!(step.kind, Kind::Known | Kind::Playable(_)))
            .is_none_or(|step| s.deck[step.order].owner == target)
    {
        return none;
    }
    let possible = game.thoughts[focus].possible;
    let useful: IdentitySet = possible
        .iter()
        .filter(|&id| !super::chop_moves::trash_identity(game, focus, id))
        .collect();
    let remaining_copies = |ids: IdentitySet| {
        ids.iter()
            .map(|id| {
                usize::from(
                    id.copies() - s.discard_stacks[id.suit_index as usize][id.rank as usize - 1],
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
            .filter(|step| matches!(step.kind, Kind::Finesse | Kind::Bluff(_) | Kind::Hidden))
            .map(|step| step.id)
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
        !s.is_basic_trash(id)
            && (prefix == 0
                || (id.suit_index == steps[prefix - 1].id.suit_index
                    && id.rank > steps[prefix - 1].id.rank))
    });
    let maybe_playable: IdentitySet = game.thoughts[focus]
        .inferred
        .iter()
        .filter(|id| !trash.contains(*id) && !steps.iter().any(|c| c.id == *id))
        .collect();
    let only_unseen =
        remaining_copies(maybe_playable) == 1 && maybe_playable.only().is_some_and(possibly_ours);
    if !no_connection && trash != possible && !only_unseen {
        return none;
    }
    game.thoughts[focus].trash = true;
    for &order in list {
        if order == focus || s.deck[order].clues.len() != 1 {
            continue;
        }
        let card = &mut game.thoughts[order];
        card.inferred = card
            .possible
            .iter()
            .filter(|&id| s.is_basic_trash(id))
            .collect();
        card.trash = true;
    }
    trash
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
fn rank_trash_finesse(
    game: &mut Game,
    giver: usize,
    target: usize,
    clue: Clue,
    list: &[usize],
    focus: usize,
    direct: IdentitySet,
) -> IdentitySet {
    let actual = visible_focus(game, target, focus, direct);
    let state = &game.state;
    if game.level < 14
        || clue.kind != 1
        || clue.value >= 5
        || state.deck[focus]
            .clues
            .last()
            .is_none_or(|c| c.turn != state.turn)
    {
        return direct;
    }
    let possible = game.thoughts[focus].possible;
    if !possible.iter().any(|id| state.is_basic_trash(id)) {
        return direct;
    }
    let search = Search {
        game,
        giver,
        target,
        list,
        direct: true,
        symmetric: false,
        receiver_ranks: 0,
    };
    let mut paths: Vec<_> = possible
        .iter()
        .filter(|id| id.rank == clue.value && !state.is_basic_trash(*id))
        .filter_map(|id| {
            let beyond = Identity {
                rank: id.rank + 1,
                ..id
            };
            let ordinary = search.path(focus, beyond);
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
    for path in paths {
        let trash = trash_finesse(game, giver, target, list, focus, &path);
        if trash.is_empty() || actual.is_some_and(|id| !trash.contains(id)) {
            continue;
        }
        let s = &game.state;
        for inference in trash.iter() {
            // A successful bluff demonstrates the whole set of plausible
            // junk identities. The receiver cannot distinguish their faces.
            let symmetric = actual.is_some_and(|face| face != inference);
            game.connections
                .record(s, focus, inference, symmetric, &path, &game.thoughts);
        }
        let mut assigned = 0;
        let assignment = Assignment {
            giver,
            focus,
            clue,
            ambiguous: direct.union(trash).len() > 1,
        };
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
        for step in path {
            assignment.apply(game, step, &mut assigned);
        }
        return direct.union(trash);
    }
    direct
}

pub(super) struct Assignment {
    pub giver: usize,
    pub focus: usize,
    pub clue: Clue,
    pub ambiguous: bool,
}

impl Assignment {
    pub(super) fn apply(&self, game: &mut Game, step: Step, assigned: &mut u64) {
        let Step { order, id, kind } = step;
        if let Kind::Playable(linked) = kind {
            playable_connection::assign(game, order, id, linked);
            return;
        }
        let state = &game.state;
        let me = &game.players[state.seat];
        let blind = matches!(kind, Kind::Finesse | Kind::Bluff(_) | Kind::Hidden);
        let hidden = matches!(kind, Kind::Hidden | Kind::HiddenPrompt);
        let doubtful = if state.deck[order].owner == state.seat {
            state.hands[state.seat]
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
        let t = &mut game.thoughts[order];
        let ids = if hidden || matches!(kind, Kind::Bluff(_)) {
            t.possible
                .iter()
                .filter(|&v| state.is_playable(v))
                .collect()
        } else {
            IdentitySet::singleton(id)
        };
        t.inferred = if *assigned & (1 << order) != 0 {
            t.inferred.union(ids)
        } else if t.uncertain {
            t.inferred.union(ids.intersect(t.finesse_ids))
        } else {
            ids
        };
        *assigned |= 1 << order;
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
) -> Resolution {
    let possible = game.thoughts[focus].possible;
    // A historical draw can have a face in deck_ids after a later reveal.
    // For a clue to ourselves that does not match a direct interpretation,
    // find_own_finesses still considers every possibility in our thoughts.
    let visible = visible_focus(game, target, focus, direct);
    if game.level >= 14 && visible.is_none_or(|id| game.state.is_basic_trash(id)) {
        let combined = rank_trash_finesse(game, giver, target, clue, list, focus, direct);
        if game.thoughts[focus].trash || visible.is_some() {
            return Resolution::Matched(combined);
        }
    }
    let s = &game.state;
    let saved = |id: Identity| {
        chop && (s.is_critical(id) && (clue.kind == 1 || id.rank != 5)
            || clue.kind == 1 && id.rank == 2 && !s.is_basic_trash(id))
    };
    // To the target a colour clue usually looks direct. A rank clue can ask
    // them to self-connect when it neither looks playable nor protects chop.
    let looks_direct = clue.kind == 0 || possible.iter().any(|id| saved(id) || s.is_playable(id));
    let search = Search {
        game,
        giver,
        target,
        list,
        direct: looks_direct,
        symmetric: false,
        receiver_ranks: 0,
    };
    if let Some(actual) = visible {
        if saved(actual) {
            // A visible chop save may also be read as a play in another suit.
            // Rank saves already included in the direct set need no connector.
            let alternatives = direct_alternatives(&search, focus, actual, clue);
            let mut ids = direct;
            for (id, steps) in alternatives.into_iter().filter(|(id, _)| !saved(*id)) {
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
            let alternatives = direct_alternatives(&search, focus, actual, clue);
            // The receiver also considers chains through our unseen hand.
            // These alternatives are fake when they require additional blind
            // plays, but still matter to the other players' action ordering.
            if giver != s.seat {
                let sym = Search {
                    symmetric: true,
                    ..search
                };
                let fake: Vec<_> = possible
                    .iter()
                    .filter(|id| {
                        !(s.is_playable(*id)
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
                        let path = sym.path(focus, id)?;
                        path.iter()
                            .any(|step| {
                                s.deck[step.order].owner == s.seat
                                    && matches!(
                                        step.kind,
                                        Kind::Finesse | Kind::Bluff(_) | Kind::Hidden
                                    )
                            })
                            .then_some((id, path))
                    })
                    .collect();
                for (id, path) in fake {
                    game.connections
                        .record(s, focus, id, true, &path, &game.thoughts);
                }
            }
            let ids = alternatives.iter().map(|(id, _)| *id).collect();
            for (id, steps) in alternatives {
                game.connections
                    .record(s, focus, id, true, &steps, &game.thoughts);
                for step in steps {
                    if let Kind::Playable(linked) = step.kind {
                        game.common.record_play_link(focus, linked, step.id);
                    }
                }
            }
            return Resolution::Matched(direct.union(ids));
        }
        let ordinary = search.path(focus, actual);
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
                            && !path[1..].iter().any(|step| step.id == *v)
                    })
                    .collect()
            };
            // The receiver sees their own later slots as unknown. Even if
            // the first play is correct, they can expect a second truthful
            // blind play of the same suit and interpret the focus differently.
            let mut symmetric_truth = false;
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
            for id in possible_focus.iter().filter(|&id| !s.is_playable(id)) {
                game.connections
                    .record(s, focus, id, actual != id, &path, &game.thoughts);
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
            let blind = &mut game.thoughts[step.order];
            blind.inferred = blind
                .inferred
                .iter()
                .filter(|&v| s.is_playable(v))
                .collect();
            blind.was_chop_moved |= blind.chop_moved;
            blind.chop_moved = false;
            blind.first_touch.get_or_insert((giver, s.turn));
            blind.mark_finesse(s.turn);
            for step in &path[1..] {
                if let Kind::Playable(linked) = step.kind {
                    game.common.record_play_link(focus, linked, step.id);
                    playable_connection::assign(game, step.order, step.id, linked);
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
        let actual_complexity = complexity(game, target, &steps);
        if actual_complexity.0 && giver == s.seat {
            let alternatives: Vec<_> = possible
                .iter()
                .filter_map(|id| {
                    let score = if saved(id) || s.is_playable(id) {
                        Some((false, false, 0, 0))
                    } else {
                        search.path(focus, id).map(|p| complexity(game, target, &p))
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
            .filter(|step| matches!(step.kind, Kind::Finesse) && s.deck[step.order].owner == s.seat)
            .count();
        let own_prompt = steps
            .iter()
            .any(|step| s.deck[step.order].owner == s.seat && matches!(step.kind, Kind::Prompt));
        let receiver_ranks = steps
            .iter()
            .filter(|step| s.deck[step.order].owner == target && matches!(step.kind, Kind::Finesse))
            .fold(0u8, |mask, step| mask | (1 << step.id.rank));
        let symmetric: Vec<_> = {
            let can_replay_own_prompts = giver != s.seat
                && known_connections
                && s.hands[s.seat]
                    .iter()
                    .any(|&o| game.thoughts[o].rewind_face.is_some() && s.deck[o].clued);
            let alternative_search = Search {
                receiver_ranks,
                ..search
            };
            possible
                .iter()
                .filter(|&id| {
                    (id.suit_index != actual.suit_index || id.rank > actual.rank)
                        && clue.matches(id)
                })
                .filter_map(|alternative| {
                    let ordinary = alternative_search.path(focus, alternative);
                    let path = if can_replay_own_prompts {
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
                    }?;
                    let blind_steps = path
                        .iter()
                        .filter(|step| {
                            matches!(step.kind, Kind::Finesse | Kind::Hidden)
                                && s.deck[step.order].owner == s.seat
                        })
                        .count();
                    // A known connector in a different suit remains a
                    // symmetric reading of an external finesse.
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
                    let external_chain = known_connections
                        && steps
                            .first()
                            .zip(path.first())
                            .is_some_and(|(real, alternative)| {
                                real.order == alternative.order
                                    && matches!(alternative.kind, Kind::Playable(_))
                            })
                        && path.iter().all(|step| {
                            matches!(step.kind, Kind::Known | Kind::Playable(_))
                                || s.deck[step.order].owner != s.seat
                                    && s.deck[step.order].owner != target
                                    && s.deck[step.order].identity == Some(step.id)
                        });
                    let prompted_path = (known_connections || own_blind > 0)
                        && giver != s.seat
                        && blind_steps == 0
                        && path
                            .iter()
                            .any(|step| matches!(step.kind, Kind::Prompt | Kind::HiddenPrompt))
                        && complexity(game, target, &path) <= actual_complexity;
                    let receiver_alternative = receiver_ranks != 0
                        && blind_steps <= own_blind
                        && complexity(game, target, &path) <= actual_complexity;
                    (own_prompt
                        && blind_steps == 0
                        && complexity(game, target, &path) <= actual_complexity
                        || receiver_alternative
                        || prompted_path
                        || external_chain
                        || known_path
                        || blind_steps > 0 && blind_steps <= own_blind)
                        .then_some((alternative, path))
                })
                .collect()
        };
        let direct = if clue.kind == 0 {
            // Colour clues skip ranks supplied by known connections on both
            // the actual and the symmetric routes. A blind play can be optional.
            direct
                .iter()
                .filter(|&id| {
                    let mut connectors = steps
                        .iter()
                        .chain(symmetric.iter().flat_map(|(_, path)| path));
                    saved(id)
                        || !connectors.any(|step| {
                            step.id == id
                                && match step.kind {
                                    Kind::Known | Kind::Prompt => true,
                                    Kind::Playable(_) => {
                                        let t = &game.thoughts[step.order];
                                        !(s.deck[step.order].owner == s.seat
                                            && t.uncertain
                                            && t.finesse_ids.contains(id))
                                    }
                                    _ => s.is_critical(id),
                                }
                        })
                })
                .collect()
        } else {
            direct
        };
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
        if intermediate_bluff {
            // A 3 bluff takes one blind play. The ordinary chain would
            // incorrectly assign a second blind card to the bluff seat.
            return Resolution::Matched(direct.union(IdentitySet::singleton(actual)));
        }
        let trash = if steps
            .iter()
            .all(|step| game.state.deck[step.order].identity.is_some())
        {
            trash_finesse(game, giver, target, list, focus, &steps)
        } else {
            IdentitySet(0)
        };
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
        let ambiguous = !direct.subtract(IdentitySet::singleton(actual)).is_empty()
            || symmetric.iter().any(|(_, path)| {
                path.iter().all(|step| {
                    game.state.deck[step.order]
                        .identity
                        .is_none_or(|face| step.accepts(face))
                })
            });
        for (inference, path) in symmetric {
            game.connections
                .record(&game.state, focus, inference, true, &path, &game.thoughts);
        }
        let mut assigned = 0;
        let assignment = Assignment {
            giver,
            focus,
            clue,
            ambiguous,
        };
        for step in steps {
            assignment.apply(game, step, &mut assigned);
        }
        return Resolution::Matched(
            direct
                .union(trash)
                .union(other_possibilities)
                .union(IdentitySet::singleton(actual)),
        );
    }
    let direct = if clue.kind == 0 {
        direct
            .iter()
            .filter(|&id| saved(id) || !colour_skips(game, giver, target, clue, list, focus, id))
            .collect()
    } else {
        direct
    };
    let mut paths: Vec<_> = possible
        .iter()
        .filter(|&id| !saved(id))
        .filter_map(|id| {
            let path = search.path(focus, id);
            let bluff = visible_bluff(&search, focus, id, clue, path.as_deref());
            bluff.or(path).map(|steps| (id, steps))
        })
        .collect();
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
                Kind::Finesse | Kind::Bluff(_) | Kind::Hidden
            ) && !s.is_critical(*id)
        });
    }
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
        paths.retain(|(id, steps)| {
            target_possible.contains(*id) && complexity(game, target, steps) <= minimum
        });
    }
    let connections: IdentitySet = paths.iter().map(|(id, _)| *id).collect();
    let mut trash = IdentitySet(0);
    for (_, steps) in &paths {
        let interpretations = trash_finesse(game, giver, target, list, focus, steps);
        for id in interpretations.iter() {
            game.connections
                .record(&game.state, focus, id, false, steps, &game.thoughts);
        }
        trash = trash.union(interpretations);
    }
    for (id, steps) in &paths {
        if target != game.state.seat {
            for step in steps {
                if let Kind::Playable(linked) = step.kind {
                    game.common.record_play_link(focus, linked, step.id);
                }
            }
        }
        game.connections
            .record(&game.state, focus, *id, false, steps, &game.thoughts);
    }
    let mut assigned = 0;
    let assignment = Assignment {
        giver,
        focus,
        clue,
        ambiguous: direct.union(all_paths).len() > 1,
    };
    for (_, steps) in paths {
        for step in steps {
            assignment.apply(game, step, &mut assigned);
        }
    }
    Resolution::Matched(direct.union(connections).union(trash))
}

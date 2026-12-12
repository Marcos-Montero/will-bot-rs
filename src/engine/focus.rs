//! Basic play connections and rank/colour save ambiguity.
//! Ported from H-Group focus-possible.js and connecting-cards.js.
use super::{beliefs::Game, playable_connection};
use crate::model::{Clue, Identity, IdentitySet};

#[derive(Clone, Copy, Debug)]
pub(super) enum Kind {
    Playable(u64),
    Known,
    Prompt,
    Finesse,
    Hidden,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Step {
    pub order: usize,
    pub id: Identity,
    pub kind: Kind,
}

fn complexity(game: &Game, target: usize, steps: &[Step]) -> (bool, usize, usize) {
    let own = |step: &Step| game.state.deck[step.order].owner == target;
    let first_on_target = steps
        .iter()
        .find(|step| !matches!(step.kind, Kind::Known | Kind::Playable(_)))
        .is_some_and(own);
    if !first_on_target {
        return (false, 0, 0);
    }
    (
        true,
        steps
            .iter()
            .filter(|s| own(s) && matches!(s.kind, Kind::Finesse | Kind::Hidden))
            .count(),
        steps
            .iter()
            .filter(|s| own(s) && matches!(s.kind, Kind::Prompt))
            .count(),
    )
}

fn after_giver(game: &Game, giver: usize, seat: usize) -> usize {
    (seat + game.state.player_count() - giver) % game.state.player_count()
}

fn prompt(game: &Game, order: usize, id: Identity) -> bool {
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
}

impl Search<'_> {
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
        for rank in start..id.rank {
            let needed = Identity {
                suit_index: id.suit_index,
                rank,
            };
            let skip = game.connections.ignored_orders(s.turn, needed);
            let skip_or_used = skip | used;
            let eligible = |o: usize| {
                skip_or_used & (1 << o) == 0
                    && !(self.list.contains(&o) && s.deck[o].clues.len() == 1)
            };
            // Known connecting plays take precedence over prompting/blind play.
            let known = s.hands.iter().flatten().copied().find(|&o| {
                eligible(o)
                    && (s.deck[o].clued || game.thoughts[o].finesse.is_some())
                    && s.deck[o].identity.is_none_or(|visible| visible == needed)
                    && game.thoughts[o].inferred.only() == Some(needed)
            });
            let mut own_unknown = None;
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
                found = playable_connection::visible(game, self.giver, needed, ignored).map(
                    |(order, linked)| Step {
                        order,
                        id: needed,
                        kind: Kind::Playable(linked),
                    },
                );
            }
            if found.is_none() {
                let n = s.player_count();
                let seats = std::iter::once(self.target).chain(
                    (1..n)
                        .map(|d| (self.giver + n - d) % n)
                        .filter(|&p| p != self.target),
                );
                for seat in seats {
                    if seat == self.target && self.direct {
                        continue;
                    }
                    // Level one permits a single forward blind connection.
                    let forward = after_giver(game, self.giver, seat)
                        < after_giver(game, self.giver, self.target);
                    let hand = &s.hands[seat];
                    let prompted = hand
                        .iter()
                        .copied()
                        .find(|&o| eligible(o) && prompt(game, o, needed));
                    if let Some(o) = prompted {
                        if s.deck[o].identity.is_some_and(|visible| visible != needed) {
                            continue;
                        }
                        let step = Step {
                            order: o,
                            id: needed,
                            kind: Kind::Prompt,
                        };
                        if seat == s.seat && s.deck[o].identity.is_none() {
                            if !game.hypothetical {
                                own_unknown = Some(step);
                            }
                            continue;
                        }
                        found = Some(step);
                        break;
                    }
                    if game.level == 1 && (!forward || blind > 0) {
                        continue;
                    }
                    let mut candidates = hand.iter().copied().filter(|&o| {
                        used & (1 << o) == 0 && !game.thoughts[o].touched(s.deck[o].clued)
                    });
                    let mut hidden = Vec::new();
                    let mut stacks = s.stacks.clone();
                    let order = loop {
                        let Some(o) = candidates.next() else {
                            break None;
                        };
                        if skip & (1 << o) != 0 {
                            break None;
                        }
                        match s.deck[o].identity {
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
                    let step = Step {
                        order,
                        id: needed,
                        kind: Kind::Finesse,
                    };
                    if seat == s.seat && s.deck[order].identity.is_none() {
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
                found = playable_connection::own(game, self.giver, needed, ignored).map(
                    |(order, linked)| Step {
                        order,
                        id: needed,
                        kind: Kind::Playable(linked),
                    },
                );
            }
            let step = found.or(own_unknown)?;
            if matches!(step.kind, Kind::Finesse) {
                blind += 1;
            }
            if game.level == 1 && matches!(step.kind, Kind::Finesse) && !steps.is_empty() {
                return None;
            }
            used |= 1 << step.order;
            steps.push(step);
        }
        Some(steps)
    }
}

struct Assignment {
    giver: usize,
    focus: usize,
    clue: Clue,
    ambiguous: bool,
}

impl Assignment {
    fn apply(&self, game: &mut Game, step: Step, assigned: &mut u64) {
        let Step { order, id, kind } = step;
        match kind {
            Kind::Playable(linked) => {
                playable_connection::assign(game, order, id, linked);
                return;
            }
            Kind::Known => return,
            _ => {}
        }
        let state = &game.state;
        let me = &game.players[state.seat];
        let blind = matches!(kind, Kind::Finesse | Kind::Hidden);
        let hidden = matches!(kind, Kind::Hidden);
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
        let t = &mut game.thoughts[order];
        let ids = if hidden {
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
            t.finesse = Some(state.turn);
            t.hidden = hidden;
        }
        if self.giver != state.seat && doubtful && t.rewind_face.is_none() {
            t.uncertain = true;
            t.finesse_ids = IdentitySet::all(state.variant)
                .iter()
                .filter(|&v| state.is_playable(v))
                .collect();
        }
    }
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
) -> IdentitySet {
    let s = &game.state;
    let possible = game.thoughts[focus].possible;
    let visible = s.deck[focus].identity;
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
    };
    if let Some(actual) = visible {
        if saved(actual) || s.is_playable(actual) || s.is_basic_trash(actual) {
            return direct;
        }
        let Some(steps) = search.path(focus, actual) else {
            return direct;
        };
        let actual_complexity = complexity(game, target, &steps);
        if actual_complexity.0 && giver == s.seat {
            let alternatives: Vec<_> = possible
                .iter()
                .filter_map(|id| {
                    let score = if saved(id) || s.is_playable(id) {
                        Some((false, 0, 0))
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
                    return alternatives
                        .into_iter()
                        .filter(|(_, cost)| *cost <= minimum)
                        .map(|(id, _)| id)
                        .collect();
                }
            }
        }
        let own_blind = steps
            .iter()
            .filter(|step| matches!(step.kind, Kind::Finesse) && s.deck[step.order].owner == s.seat)
            .count();
        let actual_playable = steps
            .iter()
            .all(|step| matches!(step.kind, Kind::Known | Kind::Playable(_)));
        let symmetric: Vec<_> = if own_blind > 0 || actual_playable {
            possible
                .iter()
                .filter(|&id| id != actual && clue.matches(id))
                .filter_map(|alternative| {
                    let path = search.path(focus, alternative)?;
                    let blind_steps = path
                        .iter()
                        .filter(|step| {
                            matches!(step.kind, Kind::Finesse) && s.deck[step.order].owner == s.seat
                        })
                        .count();
                    let uncertain_playable = actual_playable
                        && path
                            .iter()
                            .all(|step| matches!(step.kind, Kind::Known | Kind::Playable(_)));
                    (uncertain_playable || blind_steps > 0 && blind_steps <= own_blind)
                        .then_some((alternative, path))
                })
                .collect()
        } else {
            Vec::new()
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
            return direct.union(IdentitySet::singleton(actual));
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
        for (inference, path) in symmetric {
            game.connections
                .record(&game.state, focus, inference, true, &path, &game.thoughts);
        }
        let mut assigned = 0;
        let assignment = Assignment {
            giver,
            focus,
            clue,
            ambiguous: !direct
                .union(other_possibilities)
                .subtract(IdentitySet::singleton(actual))
                .is_empty(),
        };
        for step in steps {
            assignment.apply(game, step, &mut assigned);
        }
        return direct
            .union(other_possibilities)
            .union(IdentitySet::singleton(actual));
    }
    let mut paths: Vec<_> = possible
        .iter()
        .filter(|&id| !saved(id))
        .filter_map(|id| search.path(focus, id).map(|steps| (id, steps)))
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
            let Some(longer) = search.path(focus, next) else {
                return true;
            };
            let Some(continuation) = longer.get(steps.len()) else {
                return true;
            };
            // A colour clue skips over known plays and prompts. Only a
            // noncritical blind play can be the focus as well as a connection.
            matches!(continuation.kind, Kind::Finesse | Kind::Hidden) && !s.is_critical(*id)
        });
    }
    let target_possible = game.players[target].thoughts[focus].possible;
    let minimum = paths
        .iter()
        .filter(|(id, _)| target_possible.contains(*id))
        .map(|(_, steps)| complexity(game, target, steps))
        .chain((!direct.intersect(target_possible).is_empty()).then_some((false, 0, 0)))
        .min();
    if let Some(minimum) = minimum {
        paths.retain(|(id, steps)| {
            target_possible.contains(*id) && complexity(game, target, steps) <= minimum
        });
    }
    let connections: IdentitySet = paths.iter().map(|(id, _)| *id).collect();
    for (id, steps) in &paths {
        game.connections
            .record(&game.state, focus, *id, false, steps, &game.thoughts);
    }
    let mut assigned = 0;
    let assignment = Assignment {
        giver,
        focus,
        clue,
        ambiguous: direct.union(connections).len() > 1,
    };
    for (_, steps) in paths {
        for step in steps {
            assignment.apply(game, step, &mut assigned);
        }
    }
    direct.union(connections)
}

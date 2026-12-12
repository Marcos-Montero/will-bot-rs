//! Basic play connections and rank/colour save ambiguity.
//! Ported from H-Group focus-possible.js and connecting-cards.js.
use super::beliefs::Game;
use crate::model::{Clue, Identity, IdentitySet};

#[derive(Clone, Copy)]
enum Kind {
    Known,
    Prompt,
    Finesse,
}

#[derive(Clone, Copy)]
struct Step {
    order: usize,
    id: Identity,
    kind: Kind,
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
            let eligible = |o: usize| {
                used & (1 << o) == 0 && !(self.list.contains(&o) && s.deck[o].clues.len() == 1)
            };
            // Known connecting plays take precedence over prompting/blind play.
            let known = s.hands.iter().flatten().copied().find(|&o| {
                eligible(o)
                    && (s.deck[o].clued || game.thoughts[o].finesse.is_some())
                    && s.deck[o].identity.is_none_or(|visible| visible == needed)
                    && game.thoughts[o].inferred.only() == Some(needed)
            });
            let mut found = known.map(|order| Step {
                order,
                id: needed,
                kind: Kind::Known,
            });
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
                        found = Some(Step {
                            order: o,
                            id: needed,
                            kind: Kind::Prompt,
                        });
                        break;
                    }
                    if game.level == 1 && (!forward || blind > 0) {
                        continue;
                    }
                    let o = hand.iter().copied().find(|&o| {
                        eligible(o) && !s.deck[o].clued && game.thoughts[o].finesse.is_none()
                    });
                    let Some(order) = o else { continue };
                    // The observing hand can be ambiguous. Its own physical
                    // identity never participates in this match.
                    if s.deck[order]
                        .identity
                        .is_some_and(|visible| visible != needed)
                        || !game.thoughts[order].possible.contains(needed)
                    {
                        continue;
                    }
                    if s.hands.iter().enumerate().any(|(p, h)| {
                        p != self.giver
                            && h.iter().copied().any(|o| {
                                eligible(o) && s.deck[o].clued && s.deck[o].identity == Some(needed)
                            })
                    }) {
                        continue;
                    }
                    found = Some(Step {
                        order,
                        id: needed,
                        kind: Kind::Finesse,
                    });
                    blind += 1;
                    break;
                }
            }
            let step = found?;
            if game.level == 1 && matches!(step.kind, Kind::Finesse) && !steps.is_empty() {
                return None;
            }
            used |= 1 << step.order;
            steps.push(step);
        }
        Some(steps)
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
        let own_blind = steps
            .iter()
            .filter(|step| matches!(step.kind, Kind::Finesse) && s.deck[step.order].owner == s.seat)
            .count();
        let other_possibilities: IdentitySet = if own_blind > 0 {
            possible
                .iter()
                .filter(|&alternative| {
                    clue.matches(alternative)
                        && search.path(focus, alternative).is_some_and(|path| {
                            let hidden_steps = path
                                .iter()
                                .filter(|step| {
                                    matches!(step.kind, Kind::Finesse)
                                        && s.deck[step.order].owner == s.seat
                                })
                                .count();
                            hidden_steps > 0 && hidden_steps <= own_blind
                        })
                })
                .collect()
        } else {
            IdentitySet(0)
        };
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
        for Step { order, id, kind } in steps {
            if matches!(kind, Kind::Known) {
                continue;
            }
            let t = &mut game.thoughts[order];
            t.inferred = IdentitySet::singleton(id);
            if matches!(kind, Kind::Finesse) {
                t.finesse = Some(s.turn);
            }
        }
        return direct
            .union(other_possibilities)
            .union(IdentitySet::singleton(actual));
    }
    let connections: IdentitySet = possible
        .iter()
        .filter(|&id| !saved(id) && search.path(focus, id).is_some())
        .collect();
    direct.union(connections)
}

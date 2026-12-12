//! Public reveals can invalidate an earlier clue interpretation. Rebuild only
//! the observed prefix, inserting the newly public face just before the turn
//! after the draw, as in Will-Bot's identify rewind action.
use super::beliefs::Game;
use crate::model::{Event, Identity, Observation};

/// A later clue on the observer's blind-playing hand can constrain which
/// slot originally connected. These private replay annotations are derived
/// only from events already received by this seat.
#[derive(Clone, Default)]
pub(super) struct Layers {
    clues: Vec<(usize, crate::model::Clue, Vec<usize>)>,
    mistakes: Vec<usize>,
    depth: u8,
    pub conflict: Option<usize>,
}

impl Layers {
    pub fn mistake(&self, turn: usize) -> bool {
        self.mistakes.contains(&turn)
    }

    pub fn active(&self, turn: usize) -> bool {
        self.clues.iter().any(|(t, _, _)| *t == turn)
    }

    /// Take each layer until its literal clue touches exactly when it
    /// should touch the needed face. The next uncommitted slot connects.
    pub fn path(
        &self,
        game: &Game,
        needed: Identity,
        first: usize,
        used: u64,
        ignored: u64,
    ) -> Option<(Vec<super::focus::Step>, usize)> {
        let s = &game.state;
        let mut candidates = s.hands[s.seat]
            .iter()
            .copied()
            .skip_while(|&o| o != first)
            .filter(|&o| used & (1 << o) == 0 && !game.thoughts[o].touched(s.deck[o].clued));
        let mut order = candidates.next()?;
        let mut hidden = Vec::new();
        for (_, clue, list) in self.clues.iter().filter(|(t, _, _)| *t == s.turn) {
            let matching = clue.matches_in(s.variant, needed);
            while matching != list.contains(&order) {
                if ignored & (1 << order) != 0 {
                    return None;
                }
                let face =
                    game.common
                        .hypo_stacks
                        .iter()
                        .enumerate()
                        .find_map(|(suit, &stack)| {
                            let projected = Identity {
                                suit_index: suit as u8,
                                rank: stack + 1,
                            };
                            let at_needed_rank = Identity {
                                rank: needed.rank,
                                ..projected
                            };
                            (stack < 5 && (matching || clue.matches_in(s.variant, at_needed_rank)))
                                .then_some(projected)
                        })?;
                hidden.push(super::focus::Step {
                    order,
                    id: face,
                    kind: super::focus::Kind::Hidden,
                });
                order = candidates.next()?;
            }
        }
        (ignored & (1 << order) == 0).then_some((hidden, order))
    }
}

pub(super) fn resolve_layers(g: &mut Game, event: &Event) -> Result<(), String> {
    let Event::Clue { clue, list, .. } = event else {
        return Ok(());
    };
    // A second contradiction on the same historical clue makes it a
    // mistake in the JS engine's nested rewind. Its literal clue remains.
    for _ in 0..4 {
        let Some(turn) = g.layers.conflict.take() else {
            break;
        };
        let revision = (turn, *clue, list.clone());
        if g.layers.mistake(turn) {
            break;
        }
        if g.layers.depth > 0 || g.layers.clues.contains(&revision) {
            g.layers.mistakes.push(turn);
        } else {
            g.layers.clues.push(revision);
        }
        *g = rebuild(
            g,
            None,
            None,
            g.connections.ignored().to_vec(),
            g.demonstrations.clone(),
        )?;
    }
    Ok(())
}

pub(super) fn required(g: &Game, e: &Event) -> Option<(usize, Identity)> {
    let (owner, order, id, is_play, failed) = match *e {
        Event::Clue {
            target,
            clue,
            ref list,
            ..
        } => {
            return g.connections.identify_from_clue(g, target, clue, list);
        }
        Event::Play {
            player_index,
            order,
            suit_index,
            rank,
        } => (
            player_index,
            order,
            Identity { suit_index, rank },
            true,
            false,
        ),
        Event::Discard {
            player_index,
            order,
            suit_index,
            rank,
            failed,
        } => (
            player_index,
            order,
            Identity { suit_index, rank },
            false,
            failed,
        ),
        _ => return None,
    };
    if owner != g.state.seat
        || id.suit_index as usize >= g.state.variant.suits()
        || !(1..=5).contains(&id.rank)
    {
        return None;
    }
    let old = g.common.thoughts.get(order)?;
    if old.rewind_face.is_some() || g.demonstrations.iter().any(|&(o, _)| o == order) {
        return None;
    }
    let inconsistent = old.possible.len() > 1 && !old.inferred.contains(id);
    let needed = if is_play {
        old.inferred.only() != Some(id) || g.common.is_play_linked(order)
    } else {
        failed
            || (inconsistent
                && !g.state.is_basic_trash(id)
                && !g.state.hands.iter().flatten().copied().any(|o| {
                    o != order
                        && g.players[owner].identity(&g.state, o, true, false) == Some(id)
                        && g.thoughts[o].touched(g.state.deck[o].clued)
                }))
    };
    needed.then_some((order, id))
}

/// Reinterpret the identified connector from its draw. The reference copies
/// the corrected common model back into the clue while preserving each
/// observer's private literal update.
pub(super) fn identify_for_clue_fix(
    game: &mut Game,
    order: usize,
    id: Identity,
) -> Result<(), String> {
    let revised = rebuild(
        game,
        None,
        Some((order, id)),
        game.connections.ignored().to_vec(),
        game.demonstrations.clone(),
    )?;
    game.common = revised.common;
    game.connections = revised.connections;
    Ok(())
}

pub(super) fn own_reveal(
    g: &Game,
    order: usize,
    id: Identity,
    reveal: &Event,
) -> Result<Game, String> {
    rebuild(
        g,
        Some(reveal),
        Some((order, id)),
        g.connections.ignored().to_vec(),
        g.demonstrations.clone(),
    )
}

pub(super) fn rebuild_with_ignores(
    g: &Game,
    event: &Event,
    ignores: Vec<(usize, usize, Identity)>,
) -> Result<Game, String> {
    // A discarded connector can also publicly reveal an unexpected card in
    // our hand. The ignore at the clue and the identify at the draw coexist.
    rebuild(
        g,
        Some(event),
        required(g, event),
        ignores,
        g.demonstrations.clone(),
    )
}

/// A demonstrated finesse rewrites the observer's private belief from the
/// draw onward, without recording an actual card face in the public state.
fn extended_demonstrations(
    g: &Game,
    identified: &[(usize, Identity)],
    existing: &[(usize, Identity)],
) -> Option<Vec<(usize, Identity)>> {
    let mut candidates = std::collections::BTreeMap::new();
    for &(order, ids) in g.connections.identified() {
        candidates.insert(order, ids);
    }
    for &(order, id) in &g.pending_demonstrations {
        let mask = candidates
            .entry(order)
            .or_insert(crate::model::IdentitySet(0));
        *mask = mask.union(crate::model::IdentitySet::singleton(id));
    }
    let mut additions = candidates.into_iter().filter_map(|(order, ids)| {
        // A demonstrated set can have multiple readings, but the public
        // focus may already have ruled out all but one of them.
        let id = ids
            .only()
            .or_else(|| g.common.thoughts[order].inferred.intersect(ids).only())?;
        (g.state.hands[g.state.seat].contains(&order)
            && g.players[g.state.seat].thoughts[order]
                .possible
                .contains(id)
            && !identified.iter().chain(existing).any(|&(o, _)| o == order))
        .then_some((order, id))
    });
    let first = additions.next()?;
    let mut demonstrations = existing.to_vec();
    demonstrations.push(first);
    demonstrations.extend(additions);
    Some(demonstrations)
}

pub(super) fn demonstrated(g: &Game) -> Result<Option<Game>, String> {
    let Some(demonstrations) = extended_demonstrations(g, &g.identifications, &g.demonstrations)
    else {
        return Ok(None);
    };
    rebuild(
        g,
        None,
        None,
        g.connections.ignored().to_vec(),
        demonstrations,
    )
    .map(Some)
}

fn rebuild(
    g: &Game,
    event: Option<&Event>,
    new_identity: Option<(usize, Identity)>,
    ignores: Vec<(usize, usize, Identity)>,
    demonstrations: Vec<(usize, Identity)>,
) -> Result<Game, String> {
    rebuild_at_depth(g, event, new_identity, ignores, demonstrations, 0)
}

fn rebuild_at_depth(
    g: &Game,
    event: Option<&Event>,
    new_identity: Option<(usize, Identity)>,
    ignores: Vec<(usize, usize, Identity)>,
    demonstrations: Vec<(usize, Identity)>,
    depth: usize,
) -> Result<Game, String> {
    let s = &g.state;
    let blank = Observation {
        opening: s.opening.clone(),
        starting_seat: s.starting_seat,
        variant: s.variant,
        level: s.level,
        seat: s.seat,
        player_count: s.player_count(),
        hand_size: s.hand_size,
        events: vec![],
    };
    let mut rebuilt = Game::replay(&blank)?;
    rebuilt.no_stall_recurse = g.no_stall_recurse;
    rebuilt.rewind_enabled = g.rewind_enabled;
    rebuilt.layers = g.layers.clone();
    rebuilt.layers.conflict = None;
    rebuilt.layers.depth += 1;
    rebuilt.connections.set_ignored(ignores);
    let mut identified = g.identifications.clone();
    identified.extend(new_identity);
    let mut triggers = vec![vec![]; s.turn + 1];
    for (o, face, inferred) in identified
        .iter()
        .map(|&(o, id)| (o, id, false))
        .chain(demonstrations.iter().map(|&(o, id)| (o, id, true)))
    {
        let draw = s.deck.get(o).ok_or("rewind refers to an undrawn order")?;
        if let Some(trigger) = triggers.get_mut(draw.drawn_turn + 1) {
            trigger.insert(0, (o, face, inferred));
        }
    }
    let revision = |rebuilt: &mut Game, before: &Event| {
        if depth + usize::from(g.layers.depth) > 3 {
            return None;
        }
        let ignored = if let Some(entry) = rebuilt.connections.clue_revision(rebuilt, before) {
            let mut ignored = rebuilt.connections.ignored().to_vec();
            ignored.push(entry);
            ignored
        } else {
            super::connections::refused_revisions(rebuilt, before, true)?
        };
        Some(rebuild_at_depth(
            g,
            event,
            new_identity,
            ignored,
            demonstrations.clone(),
            depth + 1,
        ))
    };
    let current_reveal = match event {
        Some(Event::Play { order, .. } | Event::Discard { order, .. }) => Some(*order),
        _ => None,
    };
    // The same discarded card can connect two earlier clues. Reinterpreting
    // the first clue may reveal its dependency on the second one.
    let cancel_discard = |rebuilt: &Game, action: &Event| {
        if depth + usize::from(g.layers.depth) > 3 || !matches!(action, Event::Discard { .. }) {
            return None;
        }
        let cancel = rebuilt.discard_rewind?;
        let mut ignored = rebuilt.connections.ignored().to_vec();
        if ignored.contains(&cancel) {
            return None;
        }
        ignored.push(cancel);
        Some(rebuild_at_depth(
            g,
            event,
            new_identity,
            ignored,
            demonstrations.clone(),
            depth + 1,
        ))
    };
    let final_event = event;
    for event in &s.history {
        // Earlier action lists are caught up. The last one inherits the
        // caller's mode so a normal turn cannot defer a known finesse.
        rebuilt.catchup = g.catchup || rebuilt.state.turn < s.turn;
        let before = rebuilt.state.turn;
        if let Some(revised) = revision(&mut rebuilt, event) {
            return revised;
        }
        rebuilt.apply_event(event)?;
        if let Some(revised) = cancel_discard(&rebuilt, event) {
            return revised;
        }
        // A refusal can make a previously ambiguous finesse unique several
        // turns earlier. Replay that demonstrated identity from its draw too.
        if depth + usize::from(g.layers.depth) < 4 && matches!(event, Event::Turn { .. }) {
            if let Some(revised) = extended_demonstrations(&rebuilt, &identified, &demonstrations) {
                return rebuild_at_depth(
                    g,
                    final_event,
                    new_identity,
                    rebuilt.connections.ignored().to_vec(),
                    revised,
                    depth + 1,
                );
            }
        }
        if rebuilt.layers.conflict.is_some() && rebuilt.layers.depth <= 3 {
            resolve_layers(&mut rebuilt, event)?;
        }
        // Previously exposed faces are retained in upstream's deck_ids. The
        // current reveal only enters the historical state at its identify action.
        if let Event::Draw {
            order: o,
            player_index,
            ..
        } = *event
        {
            if let Some(known) = s.deck[o]
                .identity
                .filter(|_| player_index == s.seat && new_identity.is_none_or(|(new, _)| new != o))
            {
                rebuilt.state.identify_for_rewind(o, known)?;
            }
        }
        let turn = rebuilt.state.turn;
        if let Some(revisions) = triggers.get(turn).filter(|_| before != turn) {
            for &(o, face, inferred) in revisions {
                // A nested layer rewind can start at the present prefix.
                // Preserve discoveries already inserted by this turn.
                if inferred {
                    if !rebuilt.demonstrations.contains(&(o, face)) {
                        rebuilt.demonstrations.push((o, face));
                    }
                    rebuilt.players[s.seat].thoughts[o].demonstrated = Some(face);
                } else {
                    if !rebuilt.identifications.contains(&(o, face)) {
                        rebuilt.identifications.push((o, face));
                    }
                    if s.hands[s.seat].contains(&o) && current_reveal != Some(o) {
                        // This face follows from literal clues on a held card.
                        // Use the deduction within this reconstruction only.
                        // It is neither a visible draw nor a physical reveal.
                        rebuilt.state.deck[o].identity = Some(face);
                    } else {
                        rebuilt.state.identify_for_rewind(o, face)?;
                    }
                    rebuilt.common.thoughts[o].rewind_face = Some(face);
                }
                for view in &mut rebuilt.players {
                    if !inferred {
                        view.thoughts[o].rewind_face = Some(face);
                    }
                    view.card_elim(&rebuilt.state);
                    view.good_touch(&rebuilt.state);
                    view.refresh_links(&rebuilt.state);
                    view.update_stacks(
                        &rebuilt.state,
                        &rebuilt.connections.disproved_foci(&rebuilt.state),
                    );
                }
                rebuilt
                    .thoughts
                    .clone_from(&rebuilt.players[s.seat].thoughts);
            }
        }
    }
    rebuilt.hypothetical = g.hypothetical;
    rebuilt.catchup = g.catchup;
    if let Some(event) = event {
        if let Some(revised) = revision(&mut rebuilt, event) {
            return revised;
        }
        rebuilt.apply_event(event)?;
        if let Some(revised) = cancel_discard(&rebuilt, event) {
            return revised;
        }
    }
    rebuilt.layers.depth = g.layers.depth;
    // Keep inferred faces in the thought models. The caller's live physical
    // state, and any observation handed to the next seat, stay redacted.
    for &(order, _) in &identified {
        if rebuilt.state.hands[s.seat].contains(&order) && s.deck[order].identity.is_none() {
            rebuilt.state.deck[order].identity = None;
        }
    }
    rebuilt.identifications = identified;
    rebuilt.demonstrations = demonstrations;
    Ok(rebuilt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Variant;

    #[test]
    fn two_literal_clues_identify_an_earlier_copy_without_exposing_the_hand() {
        let mut observation: Observation = serde_json::from_str(include_str!(
            "../../oracle/fixtures/identified-copy-after-clue.json"
        ))
        .unwrap();
        let decisive = observation
            .events
            .iter()
            .rposition(|event| matches!(event, Event::Clue { .. }))
            .unwrap();
        let later = observation.events.split_off(decisive);
        let mut game = Game::replay(&observation).unwrap();
        let yellow_three = Identity {
            suit_index: 1,
            rank: 3,
        };
        assert!(game.thoughts[25].possible.contains(yellow_three));
        assert!(game.thoughts[3].possible.len() > 1);
        for event in &later {
            game.apply(event).unwrap();
        }
        assert!(game.identifications.contains(&(3, yellow_three)));
        assert_eq!(game.thoughts[3].possible.only(), Some(yellow_three));
        assert_eq!(game.thoughts[3].inferred.only(), Some(yellow_three));
        assert!(!game.thoughts[25].possible.contains(yellow_three));
        assert!(game.state.hands[game.state.seat]
            .iter()
            .all(|&order| game.state.deck[order].identity.is_none()));
    }

    #[test]
    fn inferred_rewind_remains_a_private_belief() {
        let observation: Observation =
            serde_json::from_str(include_str!("../../oracle/fixtures/blue-four.json")).unwrap();
        let game = Game::replay(&observation).unwrap();
        let id = Identity {
            suit_index: 3,
            rank: 3,
        };
        assert!(game.demonstrations.contains(&(34, id)));
        assert_eq!(game.state.deck[34].identity, None);
        assert_eq!(
            game.players[game.state.seat].identity(&game.state, 34, false, false),
            Some(id)
        );
        assert!(game.common.thoughts[34].demonstrated.is_none());
        assert!(game
            .players
            .iter()
            .enumerate()
            .all(|(seat, v)| seat == game.state.seat || v.thoughts[34].demonstrated.is_none()));
        assert!(game.state.history.iter().any(|e| matches!(
            e,
            Event::Draw {
                order: 34,
                suit_index: -1,
                rank: -1,
                ..
            }
        )));
    }

    #[test]
    fn rebuild_replays_a_nonzero_starting_seat_in_the_original_draw_order() {
        let mut obs = Observation {
            opening: None,
            starting_seat: 1,
            seat: 0,
            variant: Variant::Base,
            level: 1,
            player_count: 2,
            hand_size: 5,
            events: Vec::new(),
        };
        for order in 0..10 {
            let mine = order < 5;
            obs.events.push(Event::Draw {
                player_index: order / 5,
                order,
                suit_index: if mine { -1 } else { (order - 5) as i8 },
                rank: if mine { -1 } else { 1 },
            });
        }
        obs.events.push(Event::Clue {
            giver: 1,
            target: 0,
            clue: crate::model::Clue { kind: 1, value: 1 },
            list: vec![4],
        });
        obs.events.push(Event::Turn {
            num: 1,
            current_player_index: 0,
        });
        let game = Game::replay(&obs).unwrap();
        let rebuilt = rebuild(&game, None, None, vec![], vec![]).unwrap();
        assert_eq!(rebuilt.state, game.state);
        assert_eq!(rebuilt.state.starting_seat, 1);
    }

    #[test]
    fn own_reveal_reinterprets_only_after_the_public_action() {
        let mut observation = Observation {
            opening: None,
            starting_seat: 0,
            variant: Variant::Base,
            level: 5,
            seat: 0,
            player_count: 2,
            hand_size: 5,
            events: vec![],
        };
        for index in 0..10 {
            observation.events.push(Event::Draw {
                player_index: index / 5,
                order: index,
                suit_index: if index < 5 { -1 } else { index as i8 - 5 },
                rank: if index < 5 { -1 } else { 2 },
            });
        }
        let mut game = Game::replay(&observation).unwrap();
        assert!(game.identifications.is_empty());
        let invalid = Event::Play {
            player_index: 0,
            order: 4,
            suit_index: 250,
            rank: 6,
        };
        assert!(game.apply(&invalid).is_err());
        assert!(game.identifications.is_empty());
        let face = Identity {
            suit_index: 4,
            rank: 1,
        };
        let reveal = Event::Play {
            player_index: 0,
            order: 4,
            suit_index: 4,
            rank: 1,
        };
        game.apply(&reveal).unwrap();
        assert_eq!(game.identifications, [(4, face)]);
        assert_eq!(game.state.deck[4].identity, Some(face));
        assert!(game.state.hands[0]
            .iter()
            .all(|&o| game.state.deck[o].identity.is_none()));
        assert_eq!(game.state.history[..10], observation.events);
        let prefix = Game::replay(&observation).unwrap();
        assert_eq!(prefix.state.deck[4].identity, None);
        assert!(prefix.thoughts[4].rewind_face.is_none());
    }
}

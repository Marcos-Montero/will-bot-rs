//! Public reveals can invalidate an earlier clue interpretation. Rebuild only
//! the observed prefix, inserting the newly public face just before the turn
//! after the draw, as in Will-Bot's identify rewind action.
use super::beliefs::Game;
use crate::model::{Event, Identity, Observation};

pub(super) fn required(g: &Game, e: &Event) -> Option<(usize, Identity)> {
    let (owner, order, id, is_play, failed) = match *e {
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
    if old.rewind_face.is_some() {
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

pub(super) fn own_reveal(
    g: &Game,
    order: usize,
    id: Identity,
    reveal: &Event,
) -> Result<Game, String> {
    rebuild(
        g,
        reveal,
        Some((order, id)),
        g.connections.ignored().to_vec(),
    )
}

pub(super) fn rebuild_with_ignores(
    g: &Game,
    event: &Event,
    ignores: Vec<(usize, usize, Identity)>,
) -> Result<Game, String> {
    rebuild(g, event, None, ignores)
}

fn rebuild(
    g: &Game,
    event: &Event,
    new_identity: Option<(usize, Identity)>,
    ignores: Vec<(usize, usize, Identity)>,
) -> Result<Game, String> {
    let s = &g.state;
    let blank = Observation {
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
    rebuilt.connections.set_ignored(ignores);
    let mut identified = g.identifications.clone();
    identified.extend(new_identity);
    let mut triggers = vec![vec![]; s.turn + 1];
    for &(o, face) in &identified {
        let draw = s.deck.get(o).ok_or("rewind refers to an undrawn order")?;
        if let Some(trigger) = triggers.get_mut(draw.drawn_turn + 1) {
            trigger.push((o, face));
        }
    }
    for event in &s.history {
        let before = rebuilt.state.turn;
        rebuilt.apply_event(event)?;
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
            for &(o, face) in revisions {
                rebuilt.state.identify_for_rewind(o, face)?;
                rebuilt.common.thoughts[o].rewind_face = Some(face);
                for view in &mut rebuilt.players {
                    view.thoughts[o].rewind_face = Some(face);
                    view.card_elim(&rebuilt.state);
                    view.good_touch(&rebuilt.state);
                    view.refresh_links(&rebuilt.state);
                    view.update_stacks(&rebuilt.state);
                }
                rebuilt
                    .thoughts
                    .clone_from(&rebuilt.players[s.seat].thoughts);
            }
        }
    }
    rebuilt.apply_event(event)?;
    rebuilt.identifications = identified;
    Ok(rebuilt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Variant;

    #[test]
    fn own_reveal_reinterprets_only_after_the_public_action() {
        let mut observation = Observation {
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

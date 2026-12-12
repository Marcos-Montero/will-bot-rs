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
        old.inferred.only() != Some(id)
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
    let mut identified = g.identifications.clone();
    identified.push((order, id));
    let mut triggers = vec![vec![]; s.turn + 1];
    for &(o, face) in &identified {
        triggers[s.deck[o].drawn_turn + 1].push((o, face));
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
                .filter(|_| player_index == s.seat && o != order)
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
    rebuilt.apply_event(reveal)?;
    rebuilt.identifications = identified;
    Ok(rebuilt)
}

use super::state::{bit, index, Board};
use crate::model::{Action, Clue};
use serde_json::{json, Value};

/// Apply literal positive/negative clues and remove physical copies known to
/// be elsewhere. A singleton consumes a copy for the other slots in the hand.
fn hand_masks(board: &Board, seat: usize) -> Result<Vec<u64>, String> {
    let hand = &board.hands[seat];
    let mut remaining = [0; 35];
    for id in board.layout.identities() {
        remaining[index(id)] = board.layout.copies(id) - board.seen[index(id)];
    }
    // Looking at the recipient's hand is unnecessary to deduce its own cards.
    // Restore its visible copies; the acting seat's hidden hand stays unknown.
    for &order in hand {
        if let Some(id) = board.face(order) {
            remaining[index(id)] += 1;
        }
    }
    let mut masks = hand
        .iter()
        .map(|&order| board.literal(order))
        .collect::<Vec<_>>();
    let mut fixed = vec![false; hand.len()];
    loop {
        let available = board
            .layout
            .identities()
            .filter(|&id| remaining[index(id)] > 0)
            .fold(0, |mask, id| mask | bit(id));
        let mut changed = false;
        for (i, mask) in masks.iter_mut().enumerate() {
            if fixed[i] {
                continue;
            }
            *mask &= available;
            if *mask == 0 {
                return Err("no physical identity fits a card in hand".into());
            }
            if mask.is_power_of_two() {
                let copies = &mut remaining[mask.trailing_zeros() as usize];
                *copies = copies
                    .checked_sub(1)
                    .ok_or("too many known copies in hand")?;
                fixed[i] = true;
                changed = true;
            }
        }
        if !changed {
            return Ok(masks);
        }
    }
}

pub(super) fn beliefs(board: &Board) -> Result<Vec<Value>, String> {
    let mut rows = Vec::new();
    for (seat, hand) in board.hands.iter().enumerate() {
        for (&order, inferred) in hand.iter().zip(hand_masks(board, seat)?) {
            rows.push((
                order,
                json!({"order":order,"possible":board.literal(order),"inferred":inferred}),
            ));
        }
    }
    rows.sort_unstable_by_key(|r| r.0);
    Ok(rows.into_iter().map(|r| r.1).collect())
}

fn subset(mask: u64, allowed: u64) -> bool {
    mask != 0 && mask & !allowed == 0
}

/// Prefer guaranteed plays and clues that allow the recipient to prove a
/// play. Partial clues can identify a useful card over multiple turns.
pub(super) fn choices(board: &Board) -> Result<Vec<(Action, &'static str)>, String> {
    if !board.active() {
        return Err("no active turn for this seat".into());
    }
    let own = &board.hands[board.seat];
    let masks = hand_masks(board, board.seat)?;
    let playable = board
        .layout
        .identities()
        .filter(|&id| board.playable(id))
        .fold(0, |m, id| m | bit(id));
    let trash = board
        .layout
        .identities()
        .filter(|&id| board.trash(id))
        .fold(0, |m, id| m | bit(id));
    let mut choices = Vec::new();
    for (&order, &mask) in own.iter().zip(&masks) {
        if subset(mask, playable) {
            choices.push((Action::play(order), "known-playable"));
        }
    }
    let mut hints = Vec::new();
    if board.tokens > 0 {
        for distance in 1..board.hands.len() {
            let seat = (board.seat + distance) % board.hands.len();
            let hand = &board.hands[seat];
            let before = hand_masks(board, seat)?;
            for clue in (1..=5)
                .map(|value| Clue { kind: 1, value })
                .chain((0..5).map(|value| Clue { kind: 0, value }))
            {
                let evidence = board.layout.clue_mask(clue);
                let mut hits = 0;
                let mut gain = 0;
                let mut play_gain = 0;
                let mut proven = 0;
                for (&order, &old) in hand.iter().zip(&before) {
                    let actual = board.face(order).ok_or("clue target is not visible")?;
                    let hit = evidence & bit(actual) != 0;
                    hits += usize::from(hit);
                    let new = old & if hit { evidence } else { !evidence };
                    let removed = old.count_ones() - new.count_ones();
                    gain += removed;
                    if board.playable(actual) && !subset(old, playable) && removed > 0 {
                        proven += u32::from(subset(new, playable));
                        play_gain += removed;
                    }
                }
                if hits > 0 {
                    hints.push(((proven, play_gain, gain), Action::clue(seat, clue)));
                }
            }
        }
    }
    hints.sort_by(|a, b| b.0.cmp(&a.0));
    for &((_, improved, _), action) in &hints {
        if improved > 0 {
            choices.push((action, "play-clue"));
        }
    }
    if board.tokens < 8 {
        for (&order, &mask) in own.iter().zip(&masks) {
            if subset(mask, trash) {
                choices.push((Action::discard(order), "trash"));
            }
        }
    }
    // At low tokens retain the option to draw new cards instead of repeating
    // incomplete clues about an unplayable hand.
    if board.tokens > 1 {
        for &((_, improved, gain), action) in &hints {
            if improved == 0 && gain > 0 {
                choices.push((action, "informative-clue"));
            }
        }
    }
    if board.tokens < 8 {
        let risk = |mask: u64| {
            let mut cost = 0;
            let mut copies = 0;
            for id in board.layout.identities().filter(|&id| mask & bit(id) != 0) {
                let left = board.layout.copies(id) - board.seen[index(id)];
                let needed = !board.trash(id);
                let critical = board.spent[index(id)] + 1 == board.layout.copies(id);
                cost += u32::from(left)
                    * (u32::from(needed)
                        + 2 * u32::from(needed && critical)
                        + u32::from(board.playable(id)));
                copies += u32::from(left);
            }
            cost * 1000 / copies.max(1)
        };
        if let Some((&order, _)) = own.iter().zip(&masks).min_by_key(|(_, mask)| risk(**mask)) {
            let discard = Action::discard(order);
            if !choices.iter().any(|&(action, _)| action == discard) {
                choices.push((discard, "gunpowder-chop"));
            }
        }
    }
    if choices.is_empty() {
        if let Some(&(_, clue)) = hints.first() {
            choices.push((clue, "informative-clue"));
        } else if let Some(&order) = own.first() {
            choices.push((Action::play(order), "forced-play"));
        } else {
            return Err("no available action".into());
        }
    }
    Ok(choices)
}

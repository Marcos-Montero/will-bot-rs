// Adapted from Will-Bot 1.12.0 H-Group urgent-actions.js.
use super::{
    beliefs::Game,
    clues::{expects_clue, Candidate},
    play_order::{card_value, loaded},
};
use crate::model::{Action, Identity};

pub struct Urgent {
    pub tier: usize,
    pub action: Action,
    pub reason: &'static str,
    value: f64,
}

pub fn unlock(game: &Game, target: usize) -> Option<usize> {
    let s = &game.state;
    for &o in &s.hands[target] {
        let Some(id) = s.deck[o].identity else {
            continue;
        };
        if id.rank != s.stacks[usize::from(id.suit_index)] + 2 {
            continue;
        }
        let connector = Identity {
            rank: id.rank - 1,
            ..id
        };
        if game
            .player_possibilities(target, o)
            .iter()
            .all(|i| i == id || s.is_playable(i))
        {
            if let Some(&play) = s.hands[s.seat]
                .iter()
                .find(|&&n| game.possibilities(n).only() == Some(connector))
            {
                return Some(play);
            }
        }
    }
    None
}

pub fn find(game: &Game, candidates: &[Candidate]) -> Vec<Urgent> {
    let s = &game.state;
    let mut urgent = Vec::new();
    for d in 1..s.player_count() {
        let target = (s.seat + d) % s.player_count();
        let save = candidates
            .iter()
            .find(|c| c.save && c.action.target == target);
        let fix = candidates
            .iter()
            .find(|c| c.fix && c.action.target == target);
        let locked = s.hands[target].iter().all(|&o| {
            s.deck[o].clued
                || game.thoughts[o].chop_moved
                || s.deck[o].identity.is_some_and(|id| s.is_critical(id))
        }) && !loaded(game, target);
        if save.is_none() && !locked && fix.is_none() {
            continue;
        }
        if loaded(game, target) {
            if let Some(c) = save {
                urgent.push(Urgent {
                    tier: 10,
                    action: c.action,
                    reason: "early-save",
                    value: c.value,
                });
            }
            if fix.is_none() {
                continue;
            }
        }
        let immediate = (1..d).all(|offset| {
            let p = (s.seat + offset) % s.player_count();
            s.hands[p].iter().any(|&o| {
                game.thoughts[o].finesse.is_some()
                    && s.deck[o].identity.is_some_and(|id| s.is_playable(id))
            })
        }) && !expects_clue(game, target);
        let base = if immediate { 0 } else { 5 };
        if let Some(o) = unlock(game, target) {
            urgent.push(Urgent {
                tier: base,
                action: Action::play(o),
                reason: "unlock",
                value: f64::INFINITY,
            });
            continue;
        }
        if let Some(c) = fix.filter(|c| c.trash_fix && (save.is_some() || locked)) {
            urgent.push(Urgent {
                tier: base + 2,
                action: c.action,
                reason: "trash-fix",
                value: c.value,
            });
            continue;
        }
        if let Some(c) = save.filter(|c| !c.play && !loaded(game, target) && game.level >= 4) {
            let playables: Vec<_> = s.hands[s.seat]
                .iter()
                .copied()
                .filter(|&n| game.playable(n) && game.possibilities(n).len() > 1)
                .collect();
            let ordered = super::chop_moves::ordered_ones(game, &playables);
            if ordered
                .get(d)
                .is_some_and(|&o| super::play_order::order_chop_move(game, &playables) == Some(o))
            {
                urgent.push(Urgent {
                    tier: base + 1,
                    action: Action::play(ordered[d]),
                    reason: "save",
                    value: c.value,
                });
                continue;
            }
        }
        if !loaded(game, target) && (save.is_some() || locked) {
            let alternative = candidates.iter().find(|c| {
                c.play
                    && c.involved & (1 << target) != 0
                    && (c.value >= if locked { 0.0 } else { 1.0 }
                        || save.is_some_and(|_| game.chop(target) == Some(c.focus)))
            });
            if let Some(c) = alternative {
                urgent.push(Urgent {
                    tier: base + 4,
                    action: c.action,
                    reason: "alternative-save",
                    value: c.value,
                });
                continue;
            }
            if let Some(c) = save.filter(|c| c.safe) {
                urgent.push(Urgent {
                    tier: base + 1,
                    action: c.action,
                    reason: "save",
                    value: c.value,
                });
                continue;
            }
        }
        if let Some(c) = fix {
            urgent.push(Urgent {
                tier: if c.urgent_fix && d == 1 { 3 } else { 8 },
                action: c.action,
                reason: "fix",
                value: c.value,
            })
        }
    }
    urgent.sort_by(|a, b| {
        a.tier
            .cmp(&b.tier)
            .then_with(|| b.value.total_cmp(&a.value))
    });
    urgent
}

pub fn generation(
    game: &Game,
    best: Option<usize>,
    discard: usize,
) -> Option<(Action, &'static str)> {
    let s = &game.state;
    if s.clue_tokens != 0
        || s.player_count() < 3
        || best.is_some_and(|o| game.thoughts[o].finesse.is_some())
    {
        return None;
    }
    let next = s.next_player(s.seat);
    let later = s.next_player(next);
    let chop = game.chop(later)?;
    let id = s.deck[chop].identity?;
    if card_value(game, id, chop) < 4 || loaded(game, later) || unlock(game, later).is_some() {
        return None;
    }
    if let Some(five) = s.hands[s.seat]
        .iter()
        .copied()
        .find(|&o| game.playable(o) && game.possibilities(o).iter().all(|i| i.rank == 5))
    {
        return Some((Action::play(five), "five-for-token"));
    }
    if let Some(next_chop) = game.chop(next) {
        if s.deck[next_chop]
            .identity
            .is_some_and(|id| card_value(game, id, next_chop) < 4)
        {
            if loaded(game, next) {
                return None;
            }
            if let Some(o) = unlock(game, next) {
                return Some((Action::play(o), "unlock"));
            }
        }
    }
    Some((Action::discard(discard), "generation-discard"))
}

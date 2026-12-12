// Adapted from Will-Bot 1.12.0 H-Group urgent-actions.js.
use super::{
    beliefs::Game,
    clues::{expects_clue, touches_protection, Candidate},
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

pub fn find(
    game: &Game,
    candidates: &[Candidate],
    unknown_plays: &[usize],
    finessed: Option<usize>,
) -> Vec<Urgent> {
    let s = &game.state;
    let mut urgent = Vec::new();
    for d in 1..s.player_count() {
        let target = (s.seat + d) % s.player_count();
        let save = candidates
            .iter()
            .find(|c| c.save && c.action.target == target)
            .or_else(|| {
                candidates
                    .iter()
                    .find(|c| c.chop_play && c.value > 0.0 && c.action.target == target)
            });
        let fix = candidates
            .iter()
            .filter(|_| finessed.is_none())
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
        let potential_cluers = (1..d)
            .filter(|&offset| {
                let p = (s.seat + offset) % s.player_count();
                !s.hands[p].iter().any(|&o| {
                    game.thoughts[o].finesse.is_some()
                        && s.deck[o].identity.is_some_and(|id| s.is_playable(id))
                })
            })
            .count();
        let early = expects_clue(game, target);
        let immediate = potential_cluers == 0 && !early;
        let base = if immediate { 0 } else { 5 };
        let anxiety =
            if locked && game.level >= 9 && s.clue_tokens == 0 && game.chop(target).is_none() {
                let view = &game.players[target];
                let anxiety_order = s.hands[target].iter().copied().max_by(|&a, &b| {
                    let chance = |o: usize| {
                        let ids = view.thoughts[o].possibilities();
                        ids.iter().filter(|&i| s.is_playable(i)).count() as f64
                            / ids.len().max(1) as f64
                    };
                    chance(a).total_cmp(&chance(b)).then_with(|| a.cmp(&b))
                });
                anxiety_order
                    .and_then(|n| s.deck[n].identity)
                    .and_then(|id| {
                        s.hands[s.seat].iter().copied().find(|&o| {
                            game.playable(o)
                                && game.possibilities(o).only().is_some_and(|i| {
                                    i.suit_index == id.suit_index && i.rank + 1 == id.rank
                                })
                        })
                    })
            } else {
                None
            };
        if let Some(o) =
            anxiety.or_else(|| unlock(game, target).filter(|&o| finessed.is_none_or(|f| f == o)))
        {
            urgent.push(Urgent {
                tier: base,
                action: Action::play(o),
                reason: "unlock",
                value: f64::INFINITY,
            });
            continue;
        }
        if save.is_some() && !s.in_endgame() && game.level >= 10 {
            if let Some(o) = super::signals::targeted_gd(game, target) {
                urgent.push(Urgent {
                    tier: base,
                    action: Action::discard(o),
                    reason: "unlock",
                    value: f64::INFINITY,
                });
                continue;
            }
        }
        let play_over = |save: Option<&Candidate>| {
            candidates.iter().find(|c| {
                (c.play || save.is_some_and(|s| s.action == c.action && s.revealed_play))
                    && c.safe
                    && (save.is_some_and(|s| touches_protection(game, c, s))
                        || c.value >= if save.is_some() { 1.0 } else { 0.0 }
                            && c.play_over & (1 << target) != 0)
            })
        };
        if locked && finessed.is_none() {
            if let Some(c) = play_over(None) {
                urgent.push(Urgent {
                    tier: base + 4,
                    action: c.action,
                    reason: "alternative-save",
                    value: c.value,
                });
                continue;
            }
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
        if let Some(c) = save.filter(|c| {
            !c.gives_play && finessed.is_none() && !loaded(game, target) && game.level >= 4
        }) {
            let ordered = super::chop_moves::ordered_ones(game, unknown_plays);
            let chop_value = game
                .chop(target)
                .and_then(|o| s.deck[o].identity.map(|id| card_value(game, id, o)))
                .unwrap_or(0);
            let next_value = game
                .chop(target)
                .map(|chop| {
                    s.hands[target]
                        .iter()
                        .rev()
                        .copied()
                        .find(|&n| {
                            n != chop
                                && !game.common.thoughts[n].touched(s.deck[n].clued)
                                && !game.common.thoughts[n].chop_moved
                        })
                        .and_then(|n| s.deck[n].identity.map(|id| card_value(game, id, n)))
                        .unwrap_or(4)
                })
                .unwrap_or(4);
            if ordered.len() > d && chop_value > 0 && chop_value >= next_value {
                urgent.push(Urgent {
                    tier: base + 1,
                    action: Action::play(ordered[d]),
                    reason: "save",
                    value: c.value,
                });
                continue;
            }
        }
        if save.is_some() && finessed.is_none() && !s.in_endgame() && game.level >= 7 && d == 1 {
            let view = &game.players[s.seat];
            let has_play = s.hands[s.seat].iter().any(|&o| game.common.playable(s, o));
            let has_trash = s.hands[s.seat].iter().any(|&o| game.common.trash(s, o));
            let target_loaded = s.hands[target]
                .iter()
                .any(|&o| view.trash(s, o) || view.playable(s, o));
            if (has_play || game.level >= 14 && has_trash) && !target_loaded {
                let shout = (has_play && game.level < 14)
                    .then(|| {
                        s.hands[s.seat].iter().copied().find(|&o| {
                            s.deck[o].clued
                                && view.trash(s, o)
                                && view.thoughts[o]
                                    .inferred
                                    .iter()
                                    .all(|i| s.is_basic_trash(i))
                        })
                    })
                    .flatten();
                let scream = game.chop(target).and_then(|chop| {
                    let id = s.deck[chop].identity?;
                    let would_lock = s.hands[target].iter().all(|&o| {
                        o == chop
                            || game.players[target].thoughts[o].touched(s.deck[o].clued)
                            || game.players[target].thoughts[o].chop_moved
                    });
                    let valuable = s.is_critical(id)
                        || view.hypo_stacks[id.suit_index as usize] + 1 == id.rank;
                    (valuable
                        && (s.clue_tokens == 0
                            || s.clue_tokens == 1 && would_lock && s.is_critical(id)))
                    .then(|| game.chop(s.seat))
                    .flatten()
                });
                if let Some(o) = shout.or(scream) {
                    urgent.push(Urgent {
                        tier: base + 4,
                        action: Action::discard(o),
                        reason: "alternative-save",
                        value: f64::INFINITY,
                    });
                    continue;
                }
            }
        }
        if !loaded(game, target) && (save.is_some() || locked) {
            let tempo = save.and_then(|save| {
                candidates.iter().find(|c| {
                    game.level >= 6
                        && s.player_count() > 2
                        && (!save.gives_play || s.clue_tokens == 1)
                        && c.action.target == target
                        && c.tempo_chop
                        && c.safe
                        && c.value > 0.0
                        && game
                            .chop(target)
                            .and_then(|o| s.deck[o].identity)
                            .is_some_and(|id| !s.is_playable(id))
                })
            });
            let alternative = tempo.or_else(|| play_over(save));
            if let Some(c) = alternative {
                urgent.push(Urgent {
                    tier: base + 4,
                    action: c.action,
                    reason: "alternative-save",
                    value: c.value,
                });
                continue;
            }
            if let Some(c) = save {
                let old_value = game
                    .chop(target)
                    .and_then(|o| s.deck[o].identity.map(|id| card_value(game, id, o)))
                    .unwrap_or(4);
                if s.clue_tokens == 1
                    && !c.tempo_chop
                    && !c.trash_cm
                    && c.next_chop_value > old_value
                {
                    continue;
                }
                let double =
                    !c.trash_cm && c.next_chop_save && potential_cluers > 0 && s.clue_tokens > 1;
                if !c.safe && !double {
                    continue;
                }
                let save_tier = if double && potential_cluers == 1 && !early {
                    0
                } else {
                    base
                };
                urgent.push(Urgent {
                    tier: save_tier + 1,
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
            .then_with(|| (a.action.kind >= 2).cmp(&(b.action.kind >= 2)))
            .then_with(|| {
                if a.action.kind >= 2 {
                    b.value.total_cmp(&a.value)
                } else {
                    std::cmp::Ordering::Equal
                }
            })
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
    if card_value(game, id, chop) < 4
        || loaded(game, later)
        || super::signals::connectable_simple(game, s.seat, later, None)
        || unlock(game, later).is_some()
    {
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

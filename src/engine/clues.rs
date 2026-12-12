// Adapted from Will-Bot 1.12.0, basics/clue-result and H-Group clue finder.
use super::{beliefs::Game, play_order::card_value};
use crate::model::{Action, Clue, Event};

#[derive(serde::Serialize)]
pub struct Candidate {
    pub action: Action,
    pub defer: bool,
    pub avoidable_dupe: usize,
    pub bad_focus_dupe: bool,
    pub safe: bool,
    pub discard_value: i16,
    pub stall: Option<u8>,
    pub tempo_chop: bool,
    pub next_chop_value: i16,
    pub value: f64,
    #[serde(skip)]
    score: Score,
    pub play: bool,
    pub save: bool,
    pub chop_play: bool,
    pub gives_play: bool,
    pub expected: bool,
    pub revealed_play: bool,
    pub protected: u64,
    pub play_over: u8,
    pub save_value: f64,
    pub next_chop_save: bool,
    pub target_loaded: bool,
    pub trash_cm: bool,
    pub finesse: bool,
    pub finessed_seats: u8,
    pub involved: u8,
    pub focus: usize,
    pub bad: usize,
    pub stall_five: bool,
}
#[derive(Clone, Copy)]
struct Score {
    base: f64,
    precision: f64,
}

impl Score {
    fn value(self, remainder: i16) -> f64 {
        // Keep the addition of precision last: JS uses strict > to break ties.
        self.base - 0.1 * f64::from(remainder).powi(2) + self.precision
    }
}

impl Candidate {
    pub(super) fn set_remainder(&mut self, remainder: i16) {
        self.value = self.score.value(remainder);
    }
}

/// A late distribution clue promises a useful card when every useful face
/// compatible with the clue already has a touched copy in another hand.
pub(super) fn distribution(
    game: &Game,
    target: usize,
    clue: Clue,
    list: &[usize],
    focus: usize,
) -> Option<crate::model::IdentitySet> {
    let s = &game.state;
    if (!s.in_endgame() && usize::from(s.max_score() - s.score()) > s.variant.suits())
        || !list
            .iter()
            .any(|&o| s.deck[o].clues.len() == 1 && s.deck[o].clues[0].turn == s.turn)
    {
        return None;
    }
    let thought = &game.thoughts[focus];
    if thought
        .possibilities()
        .only()
        .is_some_and(|id| s.is_basic_trash(id))
    {
        return None;
    }
    let useful = super::beliefs::select(thought.possible, |id| {
        !s.is_basic_trash(id) && (clue.kind == 0 || id.rank == clue.value)
    });
    if useful.is_empty() {
        return None;
    }
    let all_duplicated = useful.iter().all(|id| {
        s.hands.iter().enumerate().any(|(seat, h)| {
            seat != target
                && h.iter().any(|&o| {
                    game.thoughts[o].touched(s.deck[o].clued)
                        && game.players[s.seat].identity(s, o, false, false) == Some(id)
                })
        })
    });
    all_duplicated.then_some(useful)
}

pub fn evaluate(game: &Game, target: usize, clue: Clue) -> Option<Candidate> {
    evaluate_mode(game, target, clue, None).map(|(clue, _)| clue)
}

pub(super) fn evaluate_for_stall(
    game: &Game,
    target: usize,
    clue: Clue,
    literal: &Game,
) -> Option<(Candidate, u8)> {
    evaluate_mode(game, target, clue, Some(literal))
}

fn evaluate_mode(
    game: &Game,
    target: usize,
    clue: Clue,
    literal: Option<&Game>,
) -> Option<(Candidate, u8)> {
    let stall = literal.is_some();
    let s = &game.state;
    let list = s.touched(target, clue);
    let focus = game.focus(target, &list, clue)?;
    let actual = s.deck[focus].identity?;
    let positional = super::variant_policy::positional(game, target, &list, clue).is_some();
    if clue.kind == 1 && actual.rank != clue.value && !positional {
        return None;
    }
    let giver = s.current_player;
    if !stall
        && giver != s.seat
        && s.hands[s.seat].iter().any(|&o| {
            game.thoughts[o].touched(s.deck[o].clued) && game.thoughts[o].inferred.contains(actual)
        })
    {
        return None;
    }
    if !s.in_endgame()
        && (super::connections::active_focus_blocks(game, giver, focus)
            || game.players[giver].thoughts[focus].finesse.is_some()
            || (giver == s.seat
                && game.players[giver]
                    .links
                    .iter()
                    .any(|l| l.identities.contains(actual))))
    {
        return None;
    }

    let mut after = game.clone();
    // Game.simulateClean disables rewinds for both the clue and its projected Turn.
    after.rewind_enabled = false;
    after.catchup = true;
    after.hypothetical = stall || giver != s.seat;
    after.no_stall_recurse |= after.hypothetical;
    after
        .apply(&Event::Clue {
            giver: s.current_player,
            target,
            clue,
            list: list.clone(),
        })
        .ok()?;
    after.catchup = false;
    if after.hypothetical && !after.last_clue_matches {
        return None;
    }
    let revealed_play = !s.hands[target].iter().any(|&o| game.common.playable(s, o))
        && s.hands[target]
            .iter()
            .any(|&o| after.common.playable(&after.state, o));
    let (safe, discard) = if !stall && s.current_player == s.seat {
        super::clue_safety::evaluate(game, &after, s.current_player)
    } else {
        (true, None)
    };
    let discard_value = discard
        .filter(|&o| o != 0)
        .and_then(|o| s.deck[o].identity.map(|id| card_value(game, id, o)))
        .unwrap_or(0);
    let consider_defer = s.clue_tokens < 4
        && !game.early_game
        && !s.in_endgame()
        && game.chop(giver).is_some()
        && s.hands[target]
            .iter()
            .copied()
            .find(|&o| !game.players[target].thoughts[o].touched(s.deck[o].clued))
            == Some(focus);
    // The prospective giver evaluates their hand just after the clue, before
    // the simulated Turn can acknowledge or remove a waiting connection.
    let giver_values = consider_defer.then(|| {
        (0..s.player_count())
            .map(|seat| {
                let view = &after.players[seat];
                if s.hands[seat].iter().any(|&o| {
                    super::play_order::certain_play(&after, s, view, seat, o) || view.trash(s, o)
                }) || !super::play_order::not_selfish(game, focus, seat)
                {
                    return None;
                }
                let other_chop = s.hands[seat].iter().rev().copied().find(|&o| {
                    !view.thoughts[o].touched(s.deck[o].clued) && !view.thoughts[o].chop_moved
                });
                Some(
                    other_chop
                        .and_then(|o| {
                            s.deck[o]
                                .identity
                                .map(|id| super::play_order::value_for(&after, view, id, o))
                        })
                        .unwrap_or(4),
                )
            })
            .collect::<Vec<_>>()
    });
    if giver == s.seat {
        after.catchup = true;
        after
            .apply(&Event::Turn {
                num: s.turn,
                current_player_index: s.next_player(giver),
            })
            .ok()?;
        after.catchup = false;
    }
    if game
        .connections
        .rejects_clue(game, &after, giver, target, &list)
        || s.hands.iter().flatten().any(|&o| {
            let prev = &game.common.thoughts[o];
            let next = &after.common.thoughts[o];
            (prev.finesse.is_some() || prev.called_to_play)
                && !(next.finesse.is_some() || next.called_to_play)
        })
    {
        return None;
    }
    let ResultCounts {
        involved,
        gained_orders,
        newly_clued_play,
        immediate,
        finesses,
        finessed_seats,
        playables,
        raw_new_touched,
        bad_orders,
        new_touched,
        fill,
        bad,
        bad_focus_dupe,
        avoidable_dupe,
        score,
    } = result_counts(game, &after, target, &list, actual)?;
    let value = score.value(0);
    let chop = game.chop(target);
    let moved = chop.is_some_and(|o| after.thoughts[o].chop_moved && !game.thoughts[o].chop_moved);
    let unique = !s.hands.iter().flatten().any(|&o| {
        o != focus
            && s.deck[o].identity == Some(actual)
            && !(clue == Clue { kind: 1, value: 2 } && game.chop(s.deck[o].owner) == Some(o))
    });
    let saved_elsewhere = |o: usize| {
        s.deck[o].identity.is_some_and(|id| {
            super::play_order::saved_elsewhere(game, &game.players[s.seat], id, o)
        })
    };
    let direct_save = after.last_clue_save;
    if direct_save && chop == Some(focus) {
        let saves_in_front_of_finesse = s.hands[target].iter().any(|&o| {
            o < focus
                && (game.common.thoughts[o].finesse.is_some()
                    || game.common.thoughts[o].called_to_play)
        });
        let bad_two = actual.rank == 2
            && s.hands.iter().enumerate().any(|(seat, hand)| {
                let chop = game.chop(seat);
                hand.iter().copied().any(|o| {
                    Some(o) != chop
                        && game.players[giver].identity(s, o, giver == s.seat, seat == giver)
                            == Some(actual)
                        && !(s.deck[o].clues.len() == 1 && s.deck[o].clues[0].turn == s.turn)
                })
            });
        if saves_in_front_of_finesse || bad_two {
            return None;
        }
    }
    let stall_five = after.last_clue_stall == Some(0);
    let focused_ok = after.common.thoughts[focus].inferred.contains(actual)
        && (!after.common.thoughts[focus].reset || game.common.thoughts[focus].reset);
    let invalid_secondary = s.hands[target].iter().copied().any(|o| {
        if o == focus {
            return false;
        }
        let old = &game.common.thoughts[o];
        let new = &after.common.thoughts[o];
        let id = s.deck[o].identity.unwrap();
        if new.chop_moved
            || clue == (Clue { kind: 1, value: 1 }) && super::variant_policy::has_pink(s.variant)
            || old.reset
            || !old.inferred.contains(id)
            || old.inferred.is_empty()
            || all_possible_trash(&after, o)
            || bad_orders & (1 << o) != 0
            || s.deck[o].clued
                && (s.is_basic_trash(id)
                    || super::play_order::saved_elsewhere(game, &game.players[s.seat], id, o))
            || new.possible.len() == 1
        {
            return false;
        }
        new.reset
            || (after.common.linked_orders & (1 << o) == 0
                && old.focused
                && !new.inferred.contains(id)
                && new
                    .inferred
                    .iter()
                    .all(|i| i.rank <= after.common.hypo_stacks[i.suit_index as usize] + 1))
    });
    if !focused_ok || invalid_secondary {
        return None;
    }
    // get_clue_interp rejects an unsafe play before it can be reclassified
    // as a fill-in because it produced no additional playable cards.
    if after.last_clue_matches && after.last_clue_stall.is_none()
        && !after.last_distribution && !direct_save && !moved && !safe
    {
        return None;
    }
    let play = after.last_clue_matches
        && after.last_clue_stall.is_none()
        && safe
        && focused_ok
        && !invalid_secondary
        && playables > 0
        && !stall_five
        && !(bad > 0 && bad == raw_new_touched);
    let mut stall = after.last_clue_stall.or_else(|| {
        if after.last_clue_fix {
            return None;
        }
        if !after.last_clue_matches {
            return Some(5);
        }
        if !play && playables == 0 && !direct_save && !moved {
            return Some(if new_touched > 0 || fill > 0 { 2 } else { 5 });
        }
        None
    });
    let playable_save = play && chop == Some(focus) && unique && !saved_elsewhere(focus);
    let cm_orders: Vec<_> = s.hands[target]
        .iter()
        .copied()
        .filter(|&o| after.common.thoughts[o].chop_moved && !game.common.thoughts[o].chop_moved)
        .collect();
    let retouch_cm = moved && list.iter().all(|&o| s.deck[o].clued);
    let fresh_tempo_cm = after.last_clue_stall == Some(1) && !cm_orders.is_empty() && !retouch_cm;
    if fresh_tempo_cm {
        if !safe { return None; }
        // valuable_tempo_clue requires every touched order to have been clued before.
        stall = Some(2);
    }
    let cm_save = moved && !retouch_cm && !fresh_tempo_cm && chop.is_some();
    let mut tempo_chop = false;
    if retouch_cm {
        if !safe {
            return None;
        }
        let prompt = s.hands[target]
            .iter()
            .copied()
            .find(|&o| super::focus::prompt(game, o, actual));
        let new_play = s.hands.iter().flatten().copied().any(|o| {
            gained_orders & (1 << o) != 0
                && !(s.deck[o].owner == target && game.players[target].playable(s, o))
                && game.players[target]
                    .identity(s, o, true, false)
                    .is_none_or(|id| Some(id) != s.deck[o].identity)
        });
        let tempo = prompt.is_some() && new_play;
        let valuable = playables > 1 || actual.rank != 5 && prompt != Some(focus);
        tempo_chop = tempo && !valuable;
        stall = Some(if tempo { 1 } else { 2 });
    }
    let next_chop_value = after
        .chop(target)
        .and_then(|o| s.deck[o].identity.map(|id| card_value(game, id, o)))
        .unwrap_or(4);
    let target_loaded = s.hands[target].iter().any(|&o| {
        after.players[target].trash(&after.state, o)
            || after.players[target].playable(&after.state, o)
    });
    let rank_two_dupe = clue == Clue { kind: 1, value: 2 }
        && s.hands[s.seat]
            .iter()
            .any(|&o| game.players[s.seat].thoughts[o].possible.contains(actual));
    let uncertain = s.hands.iter().flatten().any(|&o| {
        after.common.hypo_plays & (1 << o) != 0
            && game.common.thoughts[o].uncertain
            && s.deck[o]
                .identity
                .is_some_and(|id| id.suit_index == actual.suit_index && id.rank < actual.rank)
    });
    let expected_save = direct_save
        && !rank_two_dupe
        && !saved_elsewhere(focus)
        && !s.hands[target]
            .iter()
            .any(|&o| o != focus && s.deck[o].identity == Some(actual));
    let unit_save = !after.last_distribution
        && direct_save
        && unique
        && !saved_elsewhere(focus)
        && !s.hands[target]
            .iter()
            .any(|&o| o < focus && game.common.thoughts[o].finesse.is_some());
    let trash_cm = moved && s.is_basic_trash(actual);
    let saved_trash = cm_orders.iter().filter(|&&o| saved_trash(game,o)).count();
    let mut save_value = -10.0;
    if cm_save {
        let o = chop?;
        let old = s.deck[o].identity?;
        let worse_chop = !s.hands[target]
            .iter()
            .any(|&n| after.players[target].trash(&after.state, n))
            && next_chop_value > card_value(game, old, o);
        if !saved_elsewhere(o)
            && !s.is_basic_trash(old)
            && !cm_orders
                .iter()
                .any(|&n| n != o && s.deck[n].identity == Some(old))
            && !worse_chop
            && saved_trash <= (cm_orders.len() - saved_trash).min(1)
        {
            save_value = if safe {
                value
                    + 0.1
                        * f64::from(
                            cm_orders
                                .iter()
                                .map(|&n| {
                                    super::play_order::value_for(
                                        game,
                                        &after.common,
                                        s.deck[n].identity.unwrap(),
                                        n,
                                    )
                                })
                                .sum::<i16>(),
                        )
                    - 0.5 * saved_trash as f64
            } else {
                0.01
            };
        }
    } else if unit_save {
        save_value = if !safe {
            0.01
        } else if s.is_critical(actual) {
            value.max(0.1)
        } else {
            value
        };
    }
    let protected = if cm_orders.is_empty() {
        chop.map_or(0, |o| 1u64 << o)
    } else {
        cm_orders.iter().fold(0, |mask, &o| mask | (1 << o))
    };
    let play_over = play_over_targets(game, &after, gained_orders, immediate);
    let is_play = after.last_distribution || play && !direct_save && !moved;
    let next_chop_save = after
        .chop(target)
        .and_then(|o| s.deck[o].identity.map(|id| (o, id)))
        .is_some_and(|(o, id)| s.is_critical(id) || id.rank == 2 && card_value(game, id, o) == 4);
    let defer = if let Some(giver_values) = giver_values.filter(|_| is_play || save_value > -9.0) {
        let own = game.chop(giver).unwrap();
        let poss: Vec<_> = game.players[giver].thoughts[own]
            .possible
            .iter()
            .filter(|&id| !s.is_critical(id))
            .collect();
        let own_value = poss
            .iter()
            .map(|&id| {
                super::play_order::value_for(game, &game.players[giver], id, usize::MAX) as f64
            })
            .sum::<f64>()
            / poss.len().max(1) as f64;
        let mut better = false;
        for d in 1..s.player_count() {
            let seat = (giver + d) % s.player_count();
            if finessed_seats & (1 << seat) != 0 {
                break;
            }
            if seat == target {
                if game
                    .chop(target)
                    .is_some_and(|o| gained_orders & (1 << o) != 0)
                {
                    break;
                }
                continue;
            }
            if s.hands[seat].iter().any(|&o| {
                gained_orders & (1 << o) != 0
                    && game.players[seat].identity(s, o, false, false).is_none()
            }) {
                continue;
            }
            let Some(chop_value) = giver_values[seat] else {
                continue;
            };
            if chop_value > 0 && f64::from(chop_value) >= own_value {
                better = true;
                break;
            }
        }
        better
    } else {
        false
    };
    let candidate = Candidate {
        score,
        defer,
        avoidable_dupe,
        bad_focus_dupe,
        next_chop_save,
        target_loaded,
        trash_cm,
        protected,
        save_value,
        expected: expected_save || is_play && !uncertain && newly_clued_play && bad == 0,
        revealed_play,
        gives_play: playables > 0,
        play_over,
        chop_play: is_play && playable_save,
        tempo_chop,
        next_chop_value,
        action: Action::clue(target, clue),
        safe,
        discard_value,
        stall,
        value,
        play: is_play,
        save: save_value > -9.0,
        finesse: finesses > 0,
        finessed_seats,
        involved,
        focus,
        bad,
        stall_five,
    };
    let reactors = literal.map_or(0, |view| after.connections.stall_reactors(view));
    Some((candidate, reactors))
}

struct ResultCounts {
    involved: u8,
    gained_orders: u64,
    newly_clued_play: bool,
    immediate: u8,
    finesses: usize,
    finessed_seats: u8,
    playables: usize,
    raw_new_touched: usize,
    bad_orders: u64,
    new_touched: usize,
    fill: usize,
    bad: usize,
    bad_focus_dupe: bool,
    avoidable_dupe: usize,
    score: Score,
}

fn known_trash(after: &Game, order: usize) -> bool {
    let card = &after.common.thoughts[order];
    card.trash && card.possible.iter().any(|id| !after.state.is_critical(id))
        || all_possible_trash(after, order)
}

/// A conventionally marked trash card may still have a useful literal
/// possibility. Only an entirely trash set excuses a secondary reset.
fn all_possible_trash(after: &Game, order: usize) -> bool {
    after.common.thoughts[order].possible.iter().all(|id| {
        after.state.is_basic_trash(id)
            || super::play_order::saved_elsewhere(after, &after.common, id, order)
    })
}

fn result_counts(
    game: &Game,
    after: &Game,
    target: usize,
    list: &[usize],
    actual: crate::model::Identity,
) -> Option<ResultCounts> {
    let s = &game.state;
    let view = if s.current_player == s.seat {
        &game.players[s.seat]
    } else {
        &game.common
    };
    let before_plays = view.hypo_plays;
    let gains = after.common.hypo_plays & !before_plays;
    let mut involved = 0u8;
    let mut gained_orders = 0u64;
    let mut newly_clued_play = false;
    let mut immediate = 0u8;
    let mut finesses = 0;
    let mut finessed_seats = 0;
    let mut playables = 0;
    for &o in s.hands.iter().flatten() {
        let has = |mask: u64| mask & (1 << o) != 0;
        if !has(gains) {
            continue;
        }
        if s.deck[o].identity.is_some_and(|id| {
            // Clue safety may already have projected a finesse out of a hand.
            // Its former order still supplies the identity in the earlier notes.
            s.deck
                .iter()
                .enumerate()
                .any(|(p, card)| before_plays & (1 << p) != 0 && card.identity == Some(id))
                || view.links.iter().any(|link| {
                    link.identities.iter().all(|i| i == id)
                        && link.orders.iter().all(|&p| before_plays & (1 << p) != 0)
                })
        }) {
            continue;
        }
        involved |= 1 << s.deck[o].owner;
        gained_orders |= 1 << o;
        newly_clued_play |= list.contains(&o) && !s.deck[o].clued;
        if s.deck[o].identity.is_some_and(|id| s.is_playable(id))
            && after.common.thoughts[o]
                .inferred
                .iter()
                .all(|i| s.is_playable(i))
        {
            immediate |= 1 << s.deck[o].owner;
        }
        playables += 1;
        let before_card = &game.common.thoughts[o];
        let after_card = &after.common.thoughts[o];
        if (after_card.finesse.is_some() || after_card.called_to_play)
            && !(before_card.finesse.is_some() || before_card.called_to_play)
        {
            finessed_seats |= 1 << s.deck[o].owner;
            finesses += 1
        }
    }
    let mut raw_new_touched = 0;
    let mut bad_orders = 0u64;
    let mut new_touched = 0;
    let mut precision = 0;
    let mut fill = 0;
    let mut bad = 0;
    let mut bad_focus_dupe = false;
    let mut cm_dupe = 0;
    for &o in &s.hands[target] {
        let card = &s.deck[o];
        let id = card.identity?;
        let old = &game.common.thoughts[o];
        let new = &after.common.thoughts[o];
        if (card.clued || old.finesse.is_some() || old.called_to_play)
            && list.contains(&o)
            && new.possible.len() < old.possible.len()
            && (new.possible.len() == 1 || new.inferred.contains(id))
        {
            fill += 1
        }
        if card.clued || !list.contains(&o) {
            continue;
        }
        let newly_reduced =
            new.possible.len() < old.possible.len() && old.finesse.is_none() && !old.called_to_play;
        raw_new_touched += usize::from(newly_reduced);
        let useful = !known_trash(after, o);
        if !useful {
            continue;
        }
        if newly_reduced {
            new_touched += 1;
            precision += new.inferred.len();
        }
        let duplicate = s.hands.iter().flatten().copied().any(|p| {
            (s.deck[p].owner != target || p < o)
                && (game.players[s.seat].thoughts[p].touched(s.deck[p].clued)
                    || after.players[s.seat].thoughts[p].touched(after.state.deck[p].clued))
                && after.players[s.seat].identity(&after.state, p, true, false) == Some(id)
        });
        if s.is_basic_trash(id) {
            bad_orders |= 1 << o;
            bad += 1;
            bad_focus_dupe |= id == actual;
        } else if s.hands.iter().flatten().copied().any(|p| {
            p != o
                && s.deck[p].identity == Some(id)
                && after.common.thoughts[p].chop_moved
                && !after.state.deck[p].clued
        }) {
            cm_dupe += 1;
        } else if duplicate {
            bad_orders |= 1 << o;
            bad += 1;
            bad_focus_dupe |= id == actual;
        }
    }
    let touched = if new_touched > 0 {
        0.51 + 0.1 * (new_touched - 1) as f64
    } else {
        0.0
    };
    let precision = if new_touched > 0 {
        (1000.0 / (precision as f64 + 10.0)).round() / 1000.0
    } else {
        0.0
    };
    let dupe_scores = (0..s.player_count())
        .map(|seat| {
            if seat == target {
                return usize::MAX;
            }
            list.iter()
                .copied()
                .filter(|&o| !s.deck[o].clued)
                .map(|o| {
                    let id = s.deck[o].identity.unwrap();
                    if s.is_basic_trash(id) {
                        return 0;
                    }
                    s.hands[seat]
                        .iter()
                        .filter(|&&n| {
                            s.deck[n].clued
                                && game.players[seat].thoughts[n].inferred.len() > 1
                                && game.players[seat].thoughts[n].inferred.contains(id)
                        })
                        .count()
                })
                .sum()
        })
        .collect::<Vec<_>>();
    let avoidable_dupe = dupe_scores[s.current_player] - dupe_scores.iter().min().unwrap();
    let base = 0.5 * (playables + finesses) as f64 + touched + 0.01 * fill as f64
        - bad as f64
        - 0.1 * cm_dupe as f64
        - 0.1 * avoidable_dupe as f64;
    Some(ResultCounts {
        involved,
        gained_orders,
        newly_clued_play,
        immediate,
        finesses,
        finessed_seats,
        playables,
        raw_new_touched,
        bad_orders,
        new_touched,
        fill,
        bad,
        bad_focus_dupe,
        avoidable_dupe,
        score: Score { base, precision },
    })
}

pub(super) fn fix_result(
    game: &Game,
    after: &Game,
    target: usize,
    clue: Clue,
) -> Option<(usize, f64)> {
    let list = game.state.touched(target, clue);
    let focus = game.focus(target, &list, clue)?;
    let result = result_counts(game, after, target, &list, game.state.deck[focus].identity?)?;
    Some((result.bad, result.score.value(0)))
}

fn play_over_targets(game: &Game, after: &Game, gained_orders: u64, immediate: u8) -> u8 {
    let s = &game.state;
    let giver = s.current_player;
    let mut play_over = immediate;
    for &o in s
        .hands
        .iter()
        .flatten()
        .filter(|&&o| gained_orders & (1 << o) != 0)
    {
        let Some(id) = s.deck[o].identity else {
            continue;
        };
        let mut rank = s.stacks[id.suit_index as usize] + 1;
        for distance in 1..=s.player_count() {
            let seat = (giver + distance) % s.player_count();
            if seat == s.deck[o].owner {
                if rank == id.rank {
                    play_over |= 1 << seat;
                }
                break;
            }
            let connector = crate::model::Identity {
                suit_index: id.suit_index,
                rank,
            };
            if s.hands[seat].iter().any(|&n| {
                // A new connection must match in the resulting common view.
                // For an already playable card the giver can use its visible face.
                gained_orders & (1 << n) != 0
                    && after.common.identity(&after.state, n, false, false) == Some(connector)
                    || game.common.playable(s, n) && s.deck[n].identity == Some(connector)
            }) {
                rank += 1;
            }
        }
    }
    play_over
}

pub(super) fn revealed_save_play(game: &Game, save: &Candidate) -> Option<(f64, u8)> {
    if !save.safe || !save.revealed_play {
        return None;
    }
    let target = save.action.target;
    let clue = save.action.as_clue()?;
    let list = game.state.touched(target, clue);
    let mut after = game.clone();
    after
        .apply(&Event::Clue {
            giver: game.state.current_player,
            target,
            clue,
            list: list.clone(),
        })
        .ok()?;
    // save_urgency appends a fresh get_result before the simulated Turn.
    // Its remainder is zero even when the original candidate was penalized.
    // A five or trash chop move returns after team_elim. The common
    // hypothetical plays are refreshed on the next Turn, after this score.
    if !save.tempo_chop
        && (save.trash_cm || clue == (Clue { kind: 1, value: 5 }))
        && game.state.hands[target].iter().copied().any(|order| {
            !game.common.thoughts[order].chop_moved && after.common.thoughts[order].chop_moved
        })
    {
        after.common.hypo_plays = game.common.hypo_plays;
    }
    let actual = game.state.deck[save.focus].identity?;
    let result = result_counts(game, &after, target, &list, actual)?;
    let targets = play_over_targets(game, &after, result.gained_orders, result.immediate);
    Some((result.score.value(0), targets))
}

fn saved_trash(game: &Game, order: usize) -> bool {
    let s = &game.state;
    s.deck[order].identity.is_some_and(|id| s.is_basic_trash(id) ||
        s.hands.iter().flatten().any(|&other| other != order && s.deck[other].identity == Some(id)))
}

pub fn touches_protection(game: &Game, clue: &Candidate, save: &Candidate) -> bool {
    if save.action.target != clue.action.target {
        return false;
    }
    let touched = game
        .state
        .touched(clue.action.target, clue.action.as_clue().unwrap())
        .into_iter()
        .fold(0u64, |acc, o| acc | (1 << o));
    save.protected != 0 && save.protected & !touched == 0
}

fn five_distance(game: &Game, target: usize) -> usize {
    let s = &game.state;
    let hand = &s.hands[target];
    let Some(chop) = game
        .chop(target)
        .and_then(|o| hand.iter().position(|&n| n == o))
    else {
        return usize::MAX;
    };
    hand[..chop]
        .iter()
        .rposition(|&o| !s.deck[o].clued && s.deck[o].identity.is_some_and(|id| id.rank == 5))
        .map_or(usize::MAX, |five| {
            hand[five..chop]
                .iter()
                .filter(|&&o| !s.deck[o].clued)
                .count()
        })
}

/// Physical clue actions in the order used by Will-Bot's find_all_clues.
pub(super) fn all_actions(candidates: &[Candidate]) -> Vec<Action> {
    let mut choices = Vec::new();
    for c in candidates {
        if c.play {
            choices.push((0, c.action));
        }
        if c.save {
            choices.push((1, c.action));
        }
        if let Some(stall @ 0..=2) = c.stall {
            choices.push((2 + stall, c.action));
        }
    }
    choices.sort_by_key(|(category, a)| (*category, a.target, a.kind == 2, a.value));
    let mut actions = Vec::new();
    for (_, action) in choices {
        if !actions.contains(&action) {
            actions.push(action);
        }
    }
    actions
}

pub(super) fn planning_candidates(game: &Game) -> Vec<Candidate> {
    if game.state.clue_tokens == 0 {
        let mut projected = game.clone();
        projected.state.project_unavailable_clues = true;
        candidates(&projected)
    } else {
        candidates(game)
    }
}

pub fn candidates(game: &Game) -> Vec<Candidate> {
    let mut out = Vec::new();
    if game.state.clue_tokens <= 0 && !game.state.project_unavailable_clues {
        return out;
    }
    for target in 0..game.state.player_count() {
        if target == game.state.current_player {
            continue;
        }
        for clue in game.state.variant.clues() {
            if let Some(c) = evaluate(game, target, clue) {
                out.push(c)
            }
        }
    }
    for target in 0..game.state.player_count() {
        let mut best = None;
        let mut best_value = -9.0;
        for (i, c) in out
            .iter()
            .enumerate()
            .filter(|(_, c)| c.save && c.action.target == target)
        {
            if c.trash_cm
                && out.iter().any(|other| {
                    other.action.target == target
                        && (other.play || other.save)
                        && other.bad == 0
                        && game.state.hands[target].iter().all(|&order| {
                            c.protected & (1 << order) == 0 || saved_trash(game, order)
                                || game.state.deck[order].identity.is_some_and(|id|
                                    other.action.as_clue().unwrap().matches_in(game.state.variant, id))
                        })
                })
            {
                continue;
            }
            if c.save_value > best_value {
                best = Some(i);
                best_value = c.save_value;
            }
        }
        for (i, c) in out
            .iter_mut()
            .enumerate()
            .filter(|(_, c)| c.action.target == target && c.save)
        {
            c.save = Some(i) == best;
        }
    }
    if game.level >= 9 {
        if let Some(closest) = out
            .iter()
            .filter(|c| c.stall == Some(0))
            .map(|c| five_distance(game, c.action.target))
            .min()
        {
            for c in &mut out {
                if c.stall == Some(0) && five_distance(game, c.action.target) > closest {
                    c.stall = None;
                }
            }
        }
    }
    if let Some(minimum) = out
        .iter()
        .filter(|c| c.play || c.save || c.stall.is_some())
        .map(|c| c.discard_value)
        .min()
    {
        for c in &mut out {
            c.set_remainder(c.discard_value - minimum);
        }
    }
    out.sort_by(|a, b| {
        b.value
            .total_cmp(&a.value)
            .then_with(|| b.play.cmp(&a.play))
    });
    out
}

/// During the opening, an otherwise urgent save can wait if its holder has
/// an expected clue for another hand visible from this observation.
pub fn expects_clue(game: &Game, giver: usize) -> bool {
    if !game.early_game || game.state.clue_tokens <= 0 || game.state.player_count() == 2 {
        return false;
    }
    let mut turn = game.clone();
    turn.state.current_player = giver;
    turn.discard_state = None;
    for target in 0..turn.state.player_count() {
        if target == giver || target == game.state.seat {
            continue;
        }
        for clue in game.state.variant.clues() {
            if let Some(c) = evaluate(&turn, target, clue) {
                if c.expected || c.stall_five && game.level >= 2 && !game.stalled_five {
                    return true;
                }
            }
        }
    }
    false
}

pub fn severity(game: &Game, common: bool) -> u8 {
    let s = &game.state;
    let v = if common {
        &game.common
    } else {
        &game.players[s.seat]
    };
    if s.clue_tokens == 8 && s.turn != 1 {
        return 4;
    }
    if game.chop(s.seat).is_none()
        && !s.hands[s.seat]
            .iter()
            .any(|&o| v.playable(s, o) || v.trash(s, o))
    {
        return 3;
    }
    if matches!(
        game.discard_state,
        Some(super::discard::DiscardState::Scream | super::discard::DiscardState::Shout)
    ) || game.dda.is_some_and(|id| {
        game.chop(s.seat)
            .is_some_and(|o| v.thoughts[o].possible.contains(id))
    }) {
        return 2;
    }
    u8::from(game.early_game)
}

/// Upstream gives five stalls closest to chop first and iterates targets by
/// index. Tempo/fill stalls instead maximize their clue value.
pub fn best_stall<'a>(
    clues: &'a [Candidate],
    level: u8,
    play: Option<&'a Candidate>,
) -> Option<&'a Candidate> {
    let five = clues
        .iter()
        .filter(|c| c.stall == Some(0))
        .min_by_key(|c| c.action.target);
    if level == 1 || five.is_some() {
        return five.or(play);
    }
    clues
        .iter()
        .find(|c| c.stall == Some(1))
        .or_else(|| {
            clues
                .iter()
                .find(|c| c.stall.is_some_and(|n| (2..=level).contains(&n)))
        })
        .or(play)
        .or_else(|| {
            clues
                .iter()
                .filter(|c| c.stall == Some(5))
                .min_by_key(|c| (c.action.target, c.action.kind == 2, c.action.value))
        })
}

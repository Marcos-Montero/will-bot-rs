//! Candidate evaluation and partner-response prediction from both Sieve policies.
use super::{bit, Action, Game, Rules};
use crate::engine::elimination::View;
use crate::engine::endgame::{solve_policy, SearchGame};
use crate::model::{Event, Identity};

#[derive(Clone, Copy)]
struct Choice {
    action: Action,
    reason: &'static str,
    value: f64,
    fixes: bool,
}
struct Options {
    plays: Vec<usize>,
    trash: Vec<usize>,
    transfers: Vec<usize>,
}

impl Game {
    fn options(&self) -> Options {
        let s = &self.state;
        let hand = &s.hands[s.seat];
        let me = &self.players[s.seat];
        let mut plays = hand
            .iter()
            .copied()
            .filter(|&o| self.playable(me, o))
            .collect::<Vec<_>>();
        let mut trash = hand
            .iter()
            .copied()
            .filter(|&o| {
                s.deck[o].clued && me.trash(s, o)
                    || self.discard_calls & bit(o) != 0
                        && me.thoughts[o].possible.iter().any(|id| !s.is_critical(id))
            })
            .collect::<Vec<_>>();
        let mut transfers = vec![];
        let mut playable_trash = vec![];
        for &o in &plays {
            if let Some(id) = me.thoughts[o].possibilities().only() {
                let dupes = plays
                    .iter()
                    .copied()
                    .filter(|&p| p != o && me.thoughts[p].possibilities().only() == Some(id))
                    .collect::<Vec<_>>();
                let target = self.rules == Rules::Playful
                    || s.hands.iter().enumerate().any(|(seat, h)| {
                        seat != s.seat
                            && h.iter()
                                .copied()
                                .find(|&q| s.deck[q].identity == Some(id) && s.deck[q].clued)
                                .is_some_and(|q| {
                                    self.sarcastics(&self.common, seat, id).into_iter().min()
                                        == Some(q)
                                })
                    });
                if trash.contains(&o) && dupes.is_empty() && target {
                    transfers.push(o);
                }
                if (self.rules == Rules::Referential
                    && trash.contains(&o)
                    && dupes.iter().all(|&p| p < o))
                    || self.rules == Rules::Playful && dupes.iter().any(|&p| p < o)
                {
                    playable_trash.push(o);
                }
            }
        }
        plays.retain(|o| !trash.contains(o) || playable_trash.contains(o));
        trash.retain(|o| !transfers.contains(o) && !playable_trash.contains(o));
        Options {
            plays,
            trash,
            transfers,
        }
    }

    fn card_value(&self, o: usize, id: Identity) -> f64 {
        let s = &self.state;
        let me = &self.players[s.seat];
        let mut visible = 0;
        let linked = me
            .links
            .iter()
            .any(|link| link.orders.contains(&o) && link.identities.contains(id));
        for &q in s.hands.iter().flatten() {
            if self.identity(me, q, true) == Some(id) {
                visible += 1;
                if !linked
                    && q != o
                    && s.deck[q].identity.is_none_or(|face| face == id)
                    && (me.thoughts[q].touched(s.deck[q].clued) && self.discard_calls & bit(q) == 0
                        || me.thoughts[q].chop_moved)
                {
                    return 0.;
                }
            }
        }
        if s.is_basic_trash(id) || visible > 1 {
            0.
        } else if s.is_critical(id) {
            5.
        } else if id.rank == 2 && visible == 1 {
            4.
        } else {
            5. + f64::from(me.hypo_stacks[id.suit_index as usize]) - f64::from(id.rank)
        }
    }

    fn locked_discard(&self, view: &View, seat: usize) -> usize {
        let mut lowest = f64::INFINITY;
        let mut furthest = 0;
        let hand = &self.state.hands[seat];
        let mut target = hand[0];
        for &o in hand {
            let ids = view.thoughts[o].possibilities();
            let crit = ids.iter().filter(|&id| self.state.is_critical(id)).count() as f64
                / ids.len() as f64;
            let sum = ids
                .iter()
                .map(|id| {
                    let distance = i32::from(id.rank) * (if crit == 1. { 6 } else { 1 })
                        - i32::from(view.hypo_stacks[id.suit_index as usize]);
                    if distance < 0 {
                        5
                    } else {
                        distance
                    }
                })
                .sum::<i32>();
            if crit < lowest || crit == lowest && sum > furthest {
                lowest = crit;
                furthest = sum;
                target = o;
            }
        }
        target
    }

    fn clue_result(&self, next: &Game, target: usize, list: &[usize]) -> f64 {
        let s = &self.state;
        let ns = &next.state;
        let me = &self.players[s.seat];
        let (before_plays, after_plays) = if self.rules == Rules::Playful {
            (&self.common, &next.common)
        } else {
            (me, &next.players[s.seat])
        };
        let hand = &s.hands[target];
        let mut fresh = 0;
        let mut fill = 0;
        let mut elim = 0;
        let mut known_trash = 0;
        let mut bad = 0;
        let mut revealed = 0;
        let mut discards = 0.;
        let mut plays = 0;
        let mut untouched = 0;
        let mut duped = 0;
        for &o in s.hands.iter().flatten() {
            if after_plays.hypo_plays & bit(o) == 0 {
                continue;
            }
            let id = s.deck[o].identity;
            if id.is_some_and(|id| {
                s.hands
                    .iter()
                    .flatten()
                    .any(|&q| q != o && s.deck[q].identity == Some(id) && self.touched(q))
            }) {
                duped += 1;
            }
            if before_plays.hypo_plays & bit(o) != 0
                || id.is_some_and(|id| {
                    s.hands.iter().flatten().any(|&q| {
                        before_plays.hypo_plays & bit(q) != 0 && s.deck[q].identity == Some(id)
                    })
                })
            {
                continue;
            }
            plays += 1;
            if !ns.deck[o].clued {
                untouched += 1;
            }
        }
        for &o in hand {
            let Some(id) = s.deck[o].identity else {
                continue;
            };
            let old = &self.common.thoughts[o];
            let new = &next.common.thoughts[o];
            let newly = ns.deck[o].clued && !s.deck[o].clued;
            let blind = new.called_to_play || new.finesse.is_some();
            let consistent = new.possible.len() == 1 || new.inferred.contains(id);
            // Playful's 1.12.0 helper tests the order returned by find() for
            // truthiness. Order zero is a valid physical card and scores normally.
            if blind
                && (self.rules == Rules::Playful && o != 0 && !new.inferred.contains(id)
                    || self.rules == Rules::Referential
                        && next.players[s.seat].hypo_plays & bit(o) == 0)
            {
                return if self.rules == Rules::Playful {
                    -10.
                } else {
                    -100.
                };
            }
            if ns.deck[o].clued
                && next.discard_calls & bit(o) == 0
                && new.possible.len() < old.possible.len()
            {
                if newly && !old.called_to_play && old.finesse.is_none() {
                    fresh += 1;
                } else if consistent {
                    if list.contains(&o) {
                        fill += 1;
                    } else {
                        elim += 1;
                    }
                }
            }
            if next.common.trash(ns, o)
                && (if self.rules == Rules::Playful {
                    s.deck[o].clued
                } else {
                    ns.deck[o].clued
                })
                && (if self.rules == Rules::Playful {
                    !hand.iter().any(|&q| q != o && self.common.trash(s, q))
                } else {
                    !self.common.trash(s, o)
                })
            {
                revealed += 1;
            }
            let trash = newly
                && new
                    .possible
                    .iter()
                    .all(|i| ns.is_basic_trash(i) || next.common.saved_for_clue(ns, o).contains(i));
            let bad_touch = newly
                && !trash
                && (ns.is_basic_trash(id)
                    || ns.hands.iter().enumerate().any(|(p, h)| {
                        h.iter().any(|&q| {
                            q != o
                                && (p != target || q < o)
                                && (self.touched(q) || next.touched(q))
                                && next.identity(&next.players[s.seat], q, true) == Some(id)
                        })
                    }));
            if trash {
                known_trash += 1;
            } else if bad_touch {
                bad += 1;
            }
            if self.rules == Rules::Referential
                && !self.touched(o)
                && !trash
                && !bad_touch
                && !consistent
            {
                return -100.;
            }
            if next.discard_calls & bit(o) != 0 && self.discard_calls & bit(o) == 0 {
                discards += (1.5 - self.card_value(o, id)) / 3.;
            }
        }
        let score = if self.rules == Rules::Referential {
            if matches!(next.last_move, "ref play" | "reclue") && plays == 0
                || next.last_move == "reveal" && plays == 0 && known_trash > 0
            {
                return -100.;
            }
            let good = [0., 0.25, 0.5, 0.6, 0.7, 0.75]
                .get((fresh - bad + known_trash) as usize)
                .copied()
                .unwrap_or(-1.);
            good + f64::from(plays - 2 * duped)
                + 0.2 * f64::from(untouched)
                + 0.1 * f64::from(revealed)
                + 0.1 * f64::from(fill)
                + 0.05 * f64::from(elim)
                - 0.1 * f64::from(bad)
        } else {
            0.25 * f64::from(fresh - bad - known_trash)
                + f64::from(plays)
                + discards
                + 0.5 * f64::from(revealed)
                + 0.25 * f64::from(fill)
                + 0.05 * f64::from(elim)
                - 0.1 * f64::from(bad)
        };
        (score * 100.).round() / 100.
    }

    fn project_card(&self, seat: usize, o: usize, play: bool) -> Game {
        let mut g = self.clone();
        let s = &self.state;
        let id = s.deck[o]
            .identity
            .or(self.players[s.seat].thoughts[o].possibilities().only());
        g.state.project_endgame_actor(seat);
        let mut applied = false;
        if let Some(id) = id {
            let event = if play && s.is_playable(id) {
                Event::Play {
                    player_index: seat,
                    order: o,
                    suit_index: id.suit_index,
                    rank: id.rank,
                }
            } else {
                Event::Discard {
                    player_index: seat,
                    order: o,
                    suit_index: id.suit_index,
                    rank: id.rank,
                    failed: play,
                }
            };
            applied = g.apply(&event).is_ok();
        }
        if !applied {
            g.state.hands[seat].retain(|&q| q != o);
            if !play {
                g.state.clue_tokens += 1;
            }
        }
        // simulate_action acknowledges the projecting actor before their replacement.
        // This advances or breaks pending connections even on an unknown discard.
        g.apply_mode(
            &Event::Turn {
                num: g.state.turn,
                current_player_index: seat,
            },
            true,
        )
        .expect("projected actor and turn were set above");
        // The forecasting bot does not know the next draw. Preserve its hand slot
        // without assigning a real face to the fictitious replacement.
        if g.state.cards_left > 0 {
            let new = g.state.deck.len();
            if new < 64 {
                let mut c = g.state.deck[o].clone();
                c.identity = None;
                c.order = new;
                c.owner = seat;
                c.clued = false;
                c.clues.clear();
                c.drawn_turn = g.state.turn;
                c.possible = crate::model::IdentitySet::all(s.variant);
                g.state.deck.push(c);
                g.state.hands[seat].insert(0, new);
                g.state.cards_left -= 1;
                g.common.draw();
                for p in &mut g.players {
                    p.draw();
                }
                g.shifts.push(0);
                g.reasoning.push(0);
            }
        }
        g.state.project_endgame_actor(s.next_player(seat));
        g
    }

    fn forward_value(&self, steps: usize) -> f64 {
        let s = &self.state;
        if steps == s.player_count() {
            return 0.;
        }
        let seat = (s.seat + steps) % s.player_count();
        let hand = &s.hands[seat];
        let Some(&chop) = hand.first() else { return 0. };
        let weight = |x: f64| {
            x * if steps == 1 || s.clue_tokens == 0 {
                if x < 0. {
                    1.25
                } else {
                    0.25
                }
            } else {
                0.1
            }
        };
        let me = &self.players[s.seat];
        let hypo_score =
            me.hypo_stacks.iter().copied().sum::<u8>() + me.unknown_plays.count_ones() as u8;
        let sieve_trash = hypo_score != s.max_score()
            && !s.in_endgame()
            && (s.max_score() - s.score()) as usize >= s.variant.suits()
            && s.deck[chop].identity.is_some_and(|id| {
                s.is_basic_trash(id)
                    || s.hands.iter().enumerate().any(|(p, h)| {
                        h.iter().enumerate().any(|(i, &o)| {
                            o != chop
                                && s.deck[o].identity == Some(id)
                                && self.discard_calls & bit(o) == 0
                                && (i != 0 || self.loaded(&self.common, p))
                        })
                    })
            });
        let mut best = f64::NEG_INFINITY;
        for &o in hand {
            if !self.symmetric_playable(&self.common, o) {
                continue;
            }
            let diff = if s.deck[o].identity.is_some_and(|id| s.is_playable(id)) {
                if s.deck[o].identity.unwrap().rank == 5 {
                    1.75
                } else {
                    1.5
                }
            } else {
                -10.
            };
            let val = weight(diff - if sieve_trash { 10. } else { 0. });
            let rest = if steps + 1 == s.player_count() {
                0.
            } else {
                self.project_card(seat, o, true).forward_value(steps + 1)
            };
            best = best.max(val + rest);
        }
        if best.is_finite() {
            return best;
        }
        let locked = self.locked(&self.common, seat) || steps == 1 && s.clue_tokens == 8;
        if locked && s.clue_tokens > 0 {
            let mut next = self.clone();
            next.state.clue_tokens -= 1;
            return weight(if sieve_trash { -10. } else { -0.25 }) + next.forward_value(steps + 1);
        }
        let o = if locked {
            self.locked_discard(&self.players[seat], seat)
        } else {
            hand.iter()
                .copied()
                .find(|&o| self.common.trash(s, o))
                .or_else(|| {
                    hand.iter()
                        .copied()
                        .find(|&o| self.discard_calls & bit(o) != 0)
                })
                .unwrap_or(chop)
        };
        let value = s.deck[o]
            .identity
            .map(|id| self.card_value(o, id))
            .unwrap_or(1.5);
        let diff = (1.25 - value).min(if s.in_endgame() { 0. } else { 10. })
            - if !locked && o != chop && sieve_trash {
                10.
            } else {
                0.
            };
        weight(diff)
            + if steps + 1 == s.player_count() {
                0.
            } else {
                self.project_card(seat, o, false).forward_value(steps + 1)
            }
    }

    fn fix_targets(&self) -> Vec<usize> {
        let s = &self.state;
        let partner = s.next_player(s.seat);
        let fix_view = if self.rules == Rules::Referential {
            &self.players[partner]
        } else {
            &self.common
        };
        s.hands[partner]
            .iter()
            .copied()
            .filter(|&o| {
                (match self.rules {
                    Rules::Referential => self.symmetric_playable(fix_view, o),
                    Rules::Playful => self.playable(fix_view, o),
                }) && s.deck[o].identity.is_some_and(|id| !s.is_playable(id))
            })
            .collect()
    }

    fn candidate_clues(&self, options: &Options) -> Result<Vec<Choice>, String> {
        let s = &self.state;
        let partner = s.next_player(s.seat);
        let mut clues = vec![];
        let fixes = self.fix_targets();
        let actor = s.current_player;
        for action in (0..s.player_count())
            .filter(|&p| p != actor && s.clue_tokens > 0)
            .flat_map(|p| s.variant.clues().map(move |c| Action::clue(p, c)))
        {
            let Some(clue) = action.as_clue() else {
                continue;
            };
            if self.rules == Rules::Playful && action.target != partner {
                continue;
            }
            let list = s.touched(action.target, clue);
            if list.is_empty() {
                continue;
            }
            let mut hypo = self.clone();
            hypo.apply(&Event::Clue {
                giver: actor,
                target: action.target,
                clue,
                list: list.clone(),
            })?;
            let result = self.clue_result(&hypo, action.target, &list);
            let fix = action.target == partner
                && fixes.iter().any(|&o| {
                    let c = &hypo.common.thoughts[o];
                    c.reset
                        || c.inferred.is_empty()
                        || c.inferred.contains(s.deck[o].identity.unwrap())
                });
            let value = if self.rules == Rules::Playful || fix {
                result
            } else if hypo.last_move == "none (clue)" {
                -100.
            } else {
                let mult = if options.plays.is_empty() {
                    0.5
                } else if s.in_endgame() {
                    0.1
                } else {
                    0.25
                };
                mult * result - 0.25 + hypo.forward_value(1)
            };
            let reason = if fix {
                "fix-clue"
            } else {
                match hypo.last_move {
                    "ref play" => "referential-play-clue",
                    "ref dc" => "referential-discard-clue",
                    "lock" => "lock-clue",
                    "reclue" => "reclue",
                    "trash dump" => "trash-dump-clue",
                    "locked clue" => "locked-hand-clue",
                    _ => "reveal-clue",
                }
            };
            clues.push(Choice {
                action,
                reason,
                value,
                fixes: fix,
            });
        }
        Ok(clues)
    }

    fn play_priority(&self, order: usize) -> (u8, usize) {
        let s = &self.state;
        let card = &self.players[s.seat].thoughts[order];
        if card.finesse.is_some() || card.called_to_play {
            return (5, card.finesse.unwrap_or(0));
        }
        let ids = card.possibilities();
        if ids.iter().all(|id| {
            s.hands.iter().flatten().any(|&o| {
                s.deck[o].identity
                    == Some(Identity {
                        rank: id.rank + 1,
                        ..id
                    })
            })
        }) {
            return (0, 0);
        }
        let rank = ids.iter().map(|id| id.rank).min().unwrap_or(5);
        if rank == 5 {
            (2, 0)
        } else if ids.len() > 1 {
            (3, 0)
        } else {
            (4, rank as usize * 64 + order)
        }
    }

    fn playful_choice(
        &self,
        opts: &Options,
        clues: &[Choice],
        evaluated_clue: &mut bool,
    ) -> Option<Choice> {
        let s = &self.state;
        let me = &self.players[s.seat];
        let p = s.next_player(s.seat);
        let hand = &s.hands[p];
        let chop = *hand.first()?;
        let id = s.deck[chop].identity?;
        let pick = |a, reason| {
            Some(Choice {
                action: a,
                reason,
                value: 0.,
                fixes: false,
            })
        };
        let discard = || {
            pick(
                Action::discard(self.locked_discard(me, s.seat)),
                "locked-discard",
            )
        };
        let best = |choices: &[Choice]| {
            choices
                .iter()
                .copied()
                .reduce(|a, b| if b.value > a.value { b } else { a })
        };
        let fix = best(
            &clues
                .iter()
                .copied()
                .filter(|c| c.fixes)
                .collect::<Vec<_>>(),
        );
        if self.locked(me, s.seat) {
            if s.clue_tokens == 0 || self.locked(me, p) {
                return discard();
            }
            if self.card_value(chop, id) > 0.
                && me.hypo_stacks[id.suit_index as usize] + 1 == id.rank
            {
                if let Some(c) = clues
                    .iter()
                    .find(|c| c.action.kind == 2 && c.action.value == Some(id.suit_index))
                {
                    return Some(*c);
                }
            }
            if fix.is_some() {
                return fix;
            }
            let touches_chop = |c: &Choice| {
                c.action.kind == 2
                    && c.action
                        .as_clue()
                        .unwrap()
                        .possibilities(s.variant)
                        .contains(id)
            };
            *evaluated_clue |= clues.iter().any(|c| !touches_chop(c));
            let usable = clues
                .iter()
                .copied()
                .filter(|c| c.value > 0. && !touches_chop(c))
                .collect::<Vec<_>>();
            return best(&usable).or_else(discard);
        }
        if fix.is_some() {
            return fix;
        }
        let duplicate = opts
            .plays
            .iter()
            .copied()
            .find(|&o| me.thoughts[o].possibilities().only() == Some(id));
        if self.loaded(&self.common, p)
            || self.called_discard(p)
            || (s.is_playable(id) && s.turn != 1 && duplicate.is_none())
        {
            if let Some(&o) = opts.plays.iter().min_by_key(|&&o| self.play_priority(o)) {
                return pick(Action::play(o), "partner-loaded-play");
            }
            if s.clue_tokens < 8 && !s.in_endgame() {
                if let Some(&o) = opts.transfers.first() {
                    return pick(Action::discard(o), "sarcastic-discard");
                }
                if let Some(&o) = opts.trash.first() {
                    return pick(Action::discard(o), "trash-discard");
                }
                if s.clue_tokens == 0
                    || s.clue_tokens == 1
                        && matches!(
                            self.last_action(p),
                            Some(Event::Discard { .. } | Event::Play { rank: 5, .. })
                        )
                {
                    return discard();
                }
            }
        }
        if self.locked(&self.common, p) {
            let mut safe = vec![];
            for &o in opts.plays.iter().chain(&opts.transfers) {
                let Some(i) = me.thoughts[o].possibilities().only() else {
                    continue;
                };
                if let Some(q) = self.unlock(s.seat, o, i) {
                    if s.deck[q].identity
                        == Some(Identity {
                            rank: i.rank + 1,
                            ..i
                        })
                    {
                        return pick(Action::play(o), "unlock-play");
                    }
                } else {
                    safe.push(o);
                }
            }
            if let Some(&o) = opts.transfers.first() {
                return pick(Action::discard(o), "sarcastic-discard");
            }
            if let Some(&o) = opts.trash.first() {
                return pick(Action::discard(o), "trash-discard");
            }
            if let Some(&o) = safe.iter().min_by_key(|&&o| {
                let i = me.thoughts[o].possibilities().only().unwrap();
                i16::from(
                    hand.iter()
                        .filter_map(|&q| s.deck[q].identity)
                        .filter(|k| k.suit_index == i.suit_index)
                        .map(|k| k.rank)
                        .min()
                        .unwrap_or(6),
                ) - i16::from(i.rank)
            }) {
                return pick(Action::play(o), "safe-play");
            }
            return discard();
        }
        if id.rank == s.stacks[id.suit_index as usize] + 2 {
            if let Some(&o) = opts.plays.iter().find(|&&o| {
                me.thoughts[o]
                    .possibilities()
                    .only()
                    .is_some_and(|i| i.suit_index == id.suit_index)
            }) {
                return pick(Action::play(o), "chop-connection");
            }
        }
        if let Some(o) = duplicate {
            return pick(Action::discard(o), "sarcastic-chop-discard");
        }
        if s.clue_tokens < 8 {
            if let Some(&o) = opts.transfers.iter().find(|&&o| {
                me.thoughts[o]
                    .possibilities()
                    .only()
                    .is_some_and(|i| s.is_playable(i) && self.sarcastics(me, s.seat, i).len() == 1)
            }) {
                return pick(Action::discard(o), "sarcastic-discard");
            }
        }
        if let Some(&o) = opts.plays.iter().find(|&&o| {
            me.thoughts[o].possibilities().only().is_some_and(|i| {
                hand.iter().any(|&q| {
                    self.common.thoughts[q].possibilities().only()
                        == Some(Identity {
                            rank: i.rank + 1,
                            ..i
                        })
                })
            })
        }) {
            return pick(Action::play(o), "direct-connection");
        }
        if s.clue_tokens == 0 {
            return discard();
        }
        *evaluated_clue |= !clues.is_empty();
        let top = best(clues)?;
        if top.value <= 0.25 {
            if let Some(lock) = clues.iter().rev().find(|c| c.value == -2.) {
                return Some(*lock);
            }
        }
        Some(top)
    }

    pub(super) fn choose(
        &self,
        budget_ms: u64,
    ) -> Result<(Action, &'static str, Vec<Action>), String> {
        let s = &self.state;
        let legal = s.legal_actions();
        let opts = self.options();
        let mut choices = self.candidate_clues(&opts)?;
        let choose_fix = choices.iter().copied().filter(|c| c.fixes).reduce(|a, b| {
            if b.value > a.value {
                b
            } else {
                a
            }
        });
        let playful = if self.rules == Rules::Playful {
            // find_fix_clue and clue_value each simulate a clue only on the
            // selected policy branches. A direct play can still succeed at
            // the maximum replay depth.
            let mut evaluated_clue = self.playful_copy_depth > 98 && !self.fix_targets().is_empty();
            let choice = self.playful_choice(&opts, &choices, &mut evaluated_clue);
            if evaluated_clue {
                self.check_copy_depth(3)?;
            }
            choice
        } else {
            None
        };
        let no_discard =
            s.clue_tokens == 8 || s.pace() == 0 && (!choices.is_empty() || !opts.plays.is_empty());
        let mut add_card = |o: usize, play: bool, value: f64, reason| {
            let action = if play {
                Action::play(o)
            } else {
                Action::discard(o)
            };
            if legal.contains(&action) {
                let value = if self.rules == Rules::Referential {
                    value + self.project_card(s.seat, o, play).forward_value(1)
                } else {
                    value
                };
                choices.push(Choice {
                    action,
                    value,
                    reason,
                    fixes: false,
                });
            }
        };
        for &o in &opts.plays {
            add_card(o, true, 1.5, "sieve-play");
        }
        if !no_discard {
            let mult = if s.in_endgame() { 0.2 } else { 1. };
            for &o in opts.trash.iter().chain(&opts.transfers) {
                let intentional = opts.transfers.contains(&o);
                let value = if self.common.trash(s, o) {
                    1.5
                } else if intentional {
                    2.
                } else {
                    0.5
                };
                let reason = if intentional {
                    "sarcastic-discard"
                } else if self.discard_calls & bit(o) != 0 {
                    "called-discard"
                } else {
                    "trash-discard"
                };
                add_card(o, false, mult * value, reason);
            }
            if opts.plays.is_empty()
                && opts.trash.is_empty()
                && opts.transfers.is_empty()
                && !self.locked(&self.players[s.seat], s.seat)
            {
                add_card(s.hands[s.seat][0], false, mult * 0.5, "sieve-discard");
            }
        }
        choices.sort_by(|a, b| b.value.total_cmp(&a.value));
        let solved = if self.rules == Rules::Referential
            && choose_fix.is_none()
            && !choices.is_empty()
            && s.in_endgame()
            && usize::from(s.max_score() - s.score()) < 2 * s.variant.suits()
        {
            let clues = choices
                .iter()
                .filter(|c| c.action.as_clue().is_some() && c.value > -100.)
                .map(|c| c.action)
                .collect::<Vec<_>>();
            crate::engine::endgame::check_reference_arrangements(self)?;
            solve_policy(self, budget_ms, &clues)
                .filter(|a| legal.contains(a))
                .map(|action| Choice {
                    action,
                    reason: "endgame-search",
                    value: 0.,
                    fixes: false,
                })
        } else {
            None
        };
        let decision = solved
            .or(playful)
            .filter(|c| legal.contains(&c.action))
            .or(choose_fix)
            .or_else(|| choices.first().copied())
            .or_else(|| {
                let action = Action::discard(self.locked_discard(&self.players[s.seat], s.seat));
                legal.contains(&action).then_some(Choice {
                    action,
                    value: 0.,
                    reason: "locked-discard",
                    fixes: false,
                })
            })
            .ok_or("no available Sieve action")?;
        let mut actions = vec![decision.action];
        for c in choices {
            if !actions.contains(&c.action) {
                actions.push(c.action);
            }
        }
        Ok((decision.action, decision.reason, actions))
    }
}

impl SearchGame for Game {
    fn state(&self) -> &crate::model::State {
        &self.state
    }
    fn state_mut(&mut self) -> &mut crate::model::State {
        &mut self.state
    }
    fn views(&self) -> &[View] {
        &self.players
    }
    fn common(&self) -> &View {
        &self.common
    }
    fn count_other_hands_from_notes(&self) -> bool {
        self.rules == Rules::Referential
    }
    fn search_possible(&self, order: usize) -> crate::model::IdentitySet {
        self.players[self.state.seat].thoughts[order].possible
    }
    fn search_playable(&self, seat: usize, order: usize) -> bool {
        self.playable(&self.players[seat], order)
    }
    fn search_clues(&self) -> Vec<Action> {
        let mut clues = self.candidate_clues(&self.options()).unwrap_or_default();
        clues.sort_by(|a, b| b.value.total_cmp(&a.value));
        clues
            .into_iter()
            .filter(|c| c.value > -100.)
            .map(|c| c.action)
            .collect()
    }
    fn search_stall(&self) -> Option<Action> {
        self.candidate_clues(&self.options())
            .ok()?
            .into_iter()
            .reduce(|a, b| if b.value > a.value { b } else { a })
            .map(|c| c.action)
    }
    fn search_discards(&self, _deck: &[Identity]) -> Vec<Action> {
        let s = &self.state;
        let hand = &s.hands[s.current_player];
        let trash = hand
            .iter()
            .copied()
            .filter(|&o| self.saved(o) && self.common.trash(s, o))
            .map(Action::discard)
            .collect::<Vec<_>>();
        if !trash.is_empty() {
            return trash;
        }
        hand.iter()
            .find(|&&o| self.discard_calls & bit(o) != 0)
            .or(hand.first())
            .copied()
            .map(Action::discard)
            .into_iter()
            .collect()
    }
    fn search_apply(&mut self, event: &Event) -> Result<(), String> {
        self.apply(event)
    }
    fn search_project(&mut self, event: &Event) -> Result<(), String> {
        self.apply_mode(event, true)
    }
}

//! Card-count empathy, cross-elimination, Good Touch and links. Adapted from
//! Will-Bot 1.12.0 basics/player-elim.js. Each view retains its own future draw mask.
use super::beliefs::Thought;
use crate::model::{Identity, IdentitySet, State, Variant};

#[derive(Clone, Debug)]
pub struct Link {
    pub orders: Vec<usize>,
    pub identities: IdentitySet,
    pub promised: bool,
}
#[derive(Clone, Debug)]
struct PlayLink {
    connected: usize,
    orders: u64,
    prerequisites: IdentitySet,
}

#[derive(Clone, Debug)]
pub struct View {
    pub seat: Option<usize>,
    pub thoughts: Vec<Thought>,
    pub links: Vec<Link>,
    play_links: Vec<PlayLink>,
    pub hypo_stacks: Vec<u8>,
    pub hypo_orders: [Option<u8>; 30],
    pub unknown_plays: u64,
    pub hypo_plays: u64,
    pub linked_orders: u64,
    /// Observer faces replaced by a convention update on this private view.
    pub(crate) hidden_faces: u64,
    variant: Variant,
    all_possible: IdentitySet,
    /// Per identity, orders on which Good Touch removed that inference.
    eliminated: [u64; 30],
}

fn index(id: Identity) -> usize {
    usize::from(id.suit_index * 5 + id.rank - 1)
}
fn bit(order: usize) -> u64 {
    1u64 << order
}
fn orders(mut bits: u64) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        if bits == 0 {
            return None;
        }
        let o = bits.trailing_zeros() as usize;
        bits &= bits - 1;
        Some(o)
    })
}

/// The reference updates its copy index as each slot becomes certain. A card
/// whose inferences were reset is registered on the next pass instead. This
/// timing affects the private possibilities visible immediately after a draw.
struct Empathy<'a> {
    state: &'a State,
    view: &'a mut View,
    known: [u64; 30],
    hidden_from_owner: [u64; 30],
    hands: Vec<u64>,
    candidates: Vec<usize>,
    identities: IdentitySet,
}

impl<'a> Empathy<'a> {
    fn new(state: &'a State, view: &'a mut View) -> Self {
        let mut pass = Self {
            state,
            view,
            known: [0; 30],
            hidden_from_owner: [0; 30],
            hands: vec![0; state.player_count()],
            candidates: vec![],
            identities: IdentitySet(0),
        };
        for (seat, hand) in state.hands.iter().enumerate() {
            for &order in hand {
                pass.hands[seat] |= bit(order);
                let possible = pass.view.thoughts[order].possible;
                pass.identities = pass.identities.union(possible);
                if let Some(id) = pass
                    .view
                    .identity(state, order, false, pass.view.seat.is_none())
                {
                    pass.known[state.variant.log_index(id)] |= bit(order);
                    if possible.len() > 1 {
                        pass.hidden_from_owner[state.variant.log_index(id)] |= bit(order);
                    }
                }
                if possible.len() > 1
                    && (possible.len() < 5 || state.deck[order].clued)
                    && possible.iter().any(|id| !state.is_basic_trash(id))
                {
                    pass.candidates.push(order);
                }
            }
        }
        pass
    }

    fn remove(&mut self, order: usize, id: Identity) -> (bool, Option<Identity>) {
        let card = &mut self.view.thoughts[order];
        if !card.possible.contains(id) || card.possible.len() <= 1 {
            return (false, None);
        }
        let mask = IdentitySet::singleton(id);
        card.possible = card.possible.subtract(mask);
        card.inferred = card.inferred.subtract(mask);
        if card.inferred.is_empty() && !card.reset {
            card.reset_inferences();
        } else if let Some(sole) = card.possible.only() {
            self.known[self.state.variant.log_index(sole)] |= bit(order);
            self.hidden_from_owner[self.state.variant.log_index(sole)] &= !bit(order);
            self.candidates.retain(|&candidate| candidate != order);
            return (true, Some(sole));
        }
        (true, None)
    }

    fn update(&mut self, id: Identity, exclude: u8) -> (bool, Vec<Identity>) {
        let i = self.state.variant.log_index(id);
        let mut changed = false;
        let mut singletons = Vec::new();
        for (seat, hand) in self.state.hands.iter().enumerate() {
            if exclude & (1 << seat) != 0 || self.hidden_from_owner[i] & self.hands[seat] != 0 {
                continue;
            }
            for &order in hand {
                if self.known[i] & bit(order) != 0 {
                    continue;
                }
                let (removed, sole) = self.remove(order, id);
                changed |= removed;
                singletons.extend(sole);
            }
        }
        (changed, singletons)
    }

    fn basic(&mut self, ids: impl IntoIterator<Item = Identity>) -> bool {
        let mut changed = false;
        let mut next = Vec::new();
        for id in ids {
            if u32::from(self.state.base_count(id)) + self.known[self.state.variant.log_index(id)].count_ones()
                != u32::from(self.state.variant.copies(id))
            {
                continue;
            }
            self.view.all_possible = self.view.all_possible.subtract(IdentitySet::singleton(id));
            // player-elim.js recurses from the last fully accounted identity
            // in this enumeration. The other new certainties stay in the map.
            (changed, next) = self.update(id, 0);
        }
        if !next.is_empty() {
            self.basic(next);
        }
        changed
    }

    fn multiplicity(&self, ids: IdentitySet) -> i32 {
        ids.iter()
            .map(|id| i32::from(self.state.variant.copies(id) - self.state.base_count(id)))
            .sum()
    }

    fn eliminate_subset(&mut self, included: u64, ids: IdentitySet) -> bool {
        let mut excluded = 0u8;
        let mut groups: Vec<(Identity, u64)> = Vec::new();
        for &order in self
            .state
            .hands
            .iter()
            .flatten()
            .filter(|&&o| included & bit(o) != 0)
        {
            excluded |= 1 << self.state.deck[order].owner;
            if let Some(id) = self.state.deck[order]
                .identity
                .or_else(|| self.view.identity(self.state, order, false, false))
            {
                if let Some((_, group)) = groups.iter_mut().find(|(other, _)| *other == id) {
                    *group |= bit(order)
                } else {
                    groups.push((id, bit(order)));
                }
            }
        }
        for (id, group) in groups {
            if (group | self.known[self.state.variant.log_index(id)]).count_ones()
                >= u32::from(self.state.variant.copies(id) - self.state.base_count(id))
            {
                let owners =
                    orders(group).fold(0, |mask, o| mask | (1 << self.state.deck[o].owner));
                self.update(id, owners);
            }
        }
        let mut changed = false;
        for id in ids.iter() {
            changed = self.update(id, excluded).0;
        }
        self.basic(ids.iter()) || changed
    }

    fn cross(&mut self, included: u64, ids: IdentitySet, certains: u64, at: usize) -> bool {
        let needed = self.multiplicity(ids) - certains.count_ones() as i32;
        let size = included.count_ones() as i32;
        if needed > size + self.candidates.len() as i32 - at as i32 {
            return false;
        }
        if size >= 2 && size == needed && self.eliminate_subset(included, ids) {
            return true;
        }
        let Some(&next) = self.candidates.get(at) else {
            return false;
        };
        let possible = self.view.thoughts[next].possible;
        let next_included = included | bit(next);
        let next_certains = possible
            .subtract(ids)
            .iter()
            .fold(certains, |set, id| set | self.known[self.state.variant.log_index(id)])
            & !next_included;
        self.cross(next_included, ids.union(possible), next_certains, at + 1)
            || self.cross(included, ids, certains, at + 1)
    }

    fn empty_deck(&mut self) {
        let s = self.state;
        if self.view.seat.is_some() || s.cards_left > 0 {
            return;
        }
        for id in self.identities.iter() {
            let mut seen = s.base_count(id);
            let mut holders = 0u8;
            let mut unknown = 0u8;
            for (p, hand) in s.hands.iter().enumerate() {
                for &o in hand {
                    let card = s.deck[o].identity;
                    let known = self.view.identity(s, o, false, false);
                    if card == Some(id) || known == Some(id) {
                        holders |= 1 << p;
                        seen += 1;
                    }
                    if card.or(known).is_none() {
                        unknown |= 1 << p;
                    }
                }
            }
            if seen != s.variant.copies(id) {
                holders |= unknown;
            }
            for (p, hand) in s.hands.iter().enumerate() {
                if holders & (1 << p) == 0 {
                    for &o in hand {
                        self.remove(o, id);
                    }
                }
            }
        }
    }

    fn run(&mut self) {
        self.empty_deck();
        self.basic(self.identities.iter());
        while self.candidates.len() > 1 && self.cross(0, IdentitySet(0), 0, 0) {}
        self.empty_deck();
    }
}

impl View {
    pub fn new(variant: Variant, seat: Option<usize>) -> Self {
        Self {
            seat,
            thoughts: vec![],
            variant,
            all_possible: IdentitySet::all(variant),
            links: vec![],
            play_links: vec![],
            hypo_stacks: vec![0; variant.suits()],
            hypo_orders: [None; 30],
            unknown_plays: 0,
            hypo_plays: 0,
            linked_orders: 0,
            hidden_faces: 0,
            eliminated: [0; 30],
        }
    }
    pub(super) fn record_play_link(&mut self, focus: usize, orders: u64, needed: Identity) {
        if let Some(link) = self
            .play_links
            .iter_mut()
            .find(|l| l.connected == focus && l.orders == orders)
        {
            link.prerequisites = link.prerequisites.union(IdentitySet::singleton(needed));
        } else {
            self.play_links.push(PlayLink {
                connected: focus,
                orders,
                prerequisites: IdentitySet::singleton(needed),
            });
        }
    }

    pub(super) fn is_play_linked(&self, order: usize) -> bool {
        self.play_links
            .iter()
            .any(|link| link.orders & bit(order) != 0)
    }

    pub fn draw(&mut self) {
        self.thoughts.push(Thought::new(self.all_possible));
    }
    pub(super) fn identity(
        &self,
        s: &State,
        o: usize,
        infer: bool,
        symmetric: bool,
    ) -> Option<Identity> {
        let thought = &self.thoughts[o];
        thought
            .possible
            .only()
            .or_else(|| {
                (!symmetric)
                    .then_some(thought.rewind_face.or(thought.demonstrated))
                    .flatten()
            })
            .or_else(|| {
                (!symmetric && self.seat.is_some() && self.seat != Some(s.deck[o].owner) && self.hidden_faces & bit(o) == 0)
                    .then(|| s.observed_face(o))
                    .flatten()
            })
            .or_else(|| {
                infer
                    .then(|| {
                        thought
                            .info_lock
                            .and_then(IdentitySet::only)
                            .or_else(|| thought.inferred.only())
                    })
                    .flatten()
            })
    }
    pub fn card_elim(&mut self, state: &State) {
        Empathy::new(state, self).run();
    }

    fn good_touch_matches(&self, s: &State) -> ([u64; 30], [u64; 30]) {
        let mut matched = [0u64; 30];
        let mut hard = [0u64; 30];
        for (seat, hand) in s.hands.iter().enumerate() {
            if s.player_count() == 2 && self.seat.is_some_and(|p| p != seat) {
                continue;
            }
            for &o in hand {
                if !self.thoughts[o].touched(s.deck[o].clued) || self.thoughts[o].uncertain {
                    continue;
                }
                if let Some(id) =
                    self.identity(s, o, true, self.seat.is_none() || self.seat == Some(seat))
                {
                    matched[s.variant.log_index(id)] |= bit(o);
                    if self.identity(s, o, false, false) == Some(id) || self.thoughts[o].focused {
                        hard[s.variant.log_index(id)] |= bit(o);
                    }
                }
            }
        }
        (matched, hard)
    }

    pub fn good_touch(&mut self, s: &State) {
        self.good_touch_mode(s, false);
    }

    pub(crate) fn sieve_good_touch(&mut self, s: &State) {
        self.good_touch_mode(s, true);
    }

    fn good_touch_mode(&mut self, s: &State, sieve: bool) {
        // Preserve the groups from the beginning of the Good Touch pass even when
        // basic elimination reduces one of its members to a singleton.
        let mut cross_groups = if self.seat.is_none() {
            self.cross_groups(s, !sieve)
        } else {
            Vec::new()
        };
        // Register matches before removing basic trash. A new singleton exposed
        // by that removal can still lose its last inference in this pass.
        let (mut matched, mut hard) = self.good_touch_matches(s);
        let candidates: Vec<_> = s
            .hands
            .iter()
            .flatten()
            .copied()
            .filter(|&o| {
                let t = &self.thoughts[o];
                (self.seat.is_none() || s.player_count() != 2 || self.seat == Some(s.deck[o].owner))
                    && !t.trash
                    && !t.certain_finessed
                    && t.possible.len() > 1
                    && !t.inferred.is_empty()
                    && (t.touched(s.deck[o].clued) || t.chop_moved)
                    && t.possible.iter().any(|id| !s.is_basic_trash(id))
            })
            .collect();
        let mut updated = 0u64;
        for &o in &candidates {
            let t = &mut self.thoughts[o];
            let useful = t
                .inferred
                .iter()
                .filter(|&id| !s.is_basic_trash(id))
                .collect();
            if t.inferred != useful {
                updated |= bit(o);
                t.inferred = useful;
                if t.inferred.is_empty() && !t.reset && !t.chop_moved {
                    t.reset_inferences();
                }
            }
        }
        let mut processed = IdentitySet(0);
        let mut protected_orders = 0u64;
        loop {
            let mut changed = false;
            let mut queue: Vec<_> = IdentitySet::all(s.variant)
                .subtract(processed)
                .iter()
                .collect();
            let mut next = 0;
            while let Some(&id) = queue.get(next) {
                next += 1;
                let i = s.variant.log_index(id);
                let all = matched[i];
                if s.is_basic_trash(id) || all == 0 {
                    continue;
                }
                let too_many = u32::from(s.base_count(id)) + all.count_ones()
                    > u32::from(s.variant.copies(id));
                let matches = if hard[i] != 0
                    && !(too_many && orders(all).any(|o| s.deck[o].identity == Some(id)))
                {
                    hard[i]
                } else {
                    all
                };
                let actual = s
                    .hands
                    .iter()
                    .flatten()
                    .copied()
                    .filter(|&o| s.deck[o].identity == Some(id))
                    .fold(0u64, |m, o| m | bit(o));
                if orders(matches).all(|o| {
                    s.deck[o].identity.is_some_and(|a| a != id)
                        || u32::from(s.base_count(id)) + (actual & !bit(o)).count_ones()
                            == u32::from(s.variant.copies(id))
                }) {
                    continue;
                }
                let mut skip_next = false;
                for &o in &candidates {
                    if sieve && protected_orders & bit(o) != 0 {
                        continue;
                    }
                    if std::mem::take(&mut skip_next) {
                        continue;
                    }
                    let t = &self.thoughts[o];
                    let holder = s.deck[o].owner;
                    if (matches | protected_orders) & bit(o) != 0 || !t.inferred.contains(id) {
                        continue;
                    }
                    let visible = orders(matches)
                        .any(|m| s.deck[m].identity.is_none_or(|a| a == id))
                        && u32::from(s.base_count(id)) + matches.count_ones()
                            >= u32::from(s.variant.copies(id));
                    let cm = t.chop_moved && !s.deck[o].clued && self.seat.is_none();
                    if cm && !visible {
                        continue;
                    }
                    let first = t.first_touch;
                    if !(s.is_critical(id) || cm && visible)
                        && (orders(matches).all(|m| {
                            self.thoughts[m].first_touch.is_some_and(|(giver, turn)| {
                                giver == holder && turn > first.map_or(0, |(_, t)| t)
                            })
                        }) || first.is_some_and(|(giver, _)| {
                            orders(matches).all(|m| {
                                s.deck[m].owner == giver
                                    && self.thoughts[m].possibilities().len() > 1
                            })
                        }))
                    {
                        continue;
                    }
                    if self.seat.is_some()
                        && orders(matches).all(|m| {
                            s.deck[m].owner == holder && self.identity(s, m, true, true) != Some(id)
                        })
                    {
                        continue;
                    }
                    if !sieve && t.finesse
                        .is_some_and(|turn| turn != 0 && s.turn.saturating_sub(turn) <= 1)
                    {
                        self.thoughts[o].certain_finessed = true;
                        protected_orders |= bit(o);
                        // JS splices the current entry while iterating the candidates.
                        skip_next = sieve;
                        continue;
                    }
                    if (t.called_to_play || t.finesse.is_some())
                        && holder == s.seat
                        && !orders(matches).any(|m| self.thoughts[m].focused)
                    {
                        protected_orders |= bit(o);
                        // JS splices the current entry while iterating the candidates.
                        skip_next = sieve;
                        continue;
                    }
                    let t = &mut self.thoughts[o];
                    let old_len = t.inferred.len();
                    t.inferred = t.inferred.subtract(IdentitySet::singleton(id));
                    if !cm {
                        if t.inferred.is_empty() && !t.reset {
                            t.reset_inferences();
                        } else if old_len > 1 && updated & bit(o) == 0 {
                            // The JS pass revisits a newly exposed singleton even
                            // if its identity was already on this pass's worklist.
                            if let Some(new_id) =
                                t.inferred.only().filter(|&v| !s.is_basic_trash(v))
                            {
                                queue.push(new_id);
                            }
                        }
                    }
                    updated |= bit(o);
                    self.eliminated[i] |= bit(o);
                    processed = processed.union(IdentitySet::singleton(id));
                    changed = true;
                }
            }
            if self.seat.is_none() {
                // The original keeps its initial groups while ordinary Good
                // Touch is running. A newly identified member can in turn
                // eliminate its face from another hand in the same pass.
                for (ids, orders) in self.cross_groups(s, !sieve) {
                    if let Some((_, group)) = cross_groups.iter_mut().find(|(p, _)| *p == ids) {
                        for order in orders {
                            if !group.contains(&order) {
                                group.push(order);
                            }
                        }
                    } else {
                        cross_groups.push((ids, orders));
                    }
                }
                changed |= self.cross_good_touch(s, cross_groups.clone());
            }
            if !changed {
                break;
            }
            (matched, hard) = self.good_touch_matches(s);
        }
    }

    fn cross_groups(&self, s: &State, only_unknown: bool) -> Vec<(IdentitySet, Vec<usize>)> {
        let mut groups = Vec::<(IdentitySet, Vec<usize>)>::new();
        for &o in s.hands.iter().flatten() {
            if only_unknown && (self.thoughts[o].uncertain || self.identity(s, o, true, true).is_some()) {
                continue;
            }
            let p = self.thoughts[o].inferred;
            if self.thoughts[o].touched(s.deck[o].clued) && (2..5).contains(&p.len()) {
                if let Some((_, orders)) = groups.iter_mut().find(|(ids, _)| *ids == p) {
                    orders.push(o);
                } else {
                    groups.push((p, vec![o]));
                }
            }
        }
        groups
    }

    fn cross_good_touch(&mut self, s: &State, groups: Vec<(IdentitySet, Vec<usize>)>) -> bool {
        let mut changed = false;
        for (p, group) in groups {
            if p.len() != group.len() {
                continue;
            }
            for &o in &group {
                for &other in &group {
                    let a = &s.deck[o];
                    let b = &s.deck[other];
                    let Some(id) = b.identity else {
                        continue;
                    };
                    if a.owner == b.owner {
                        continue;
                    }
                    let first = self.thoughts[o].first_touch;
                    let asymmetric =
                        self.thoughts[other]
                            .first_touch
                            .is_some_and(|(giver, turn)| {
                                giver == a.owner && turn > first.map_or(0, |(_, t)| t)
                            })
                            || first.is_some_and(|(giver, _)| {
                                giver == b.owner && self.thoughts[other].possibilities().len() > 1
                            });
                    if (s.is_critical(id) || !asymmetric) && self.thoughts[o].inferred.contains(id) {
                        changed = true;
                        self.thoughts[o].inferred = self.thoughts[o]
                            .inferred
                            .subtract(IdentitySet::singleton(id));
                    }
                }
            }
        }
        changed
    }

    fn focused_link(&self, orders: &[usize], identities: IdentitySet) -> bool {
        identities.len() == 1 && orders.iter().filter(|&&o| self.thoughts[o].focused).count() == 1
    }

    /// The focused member of a singleton link has the promised face. Its
    /// siblings lose it, handling a reset exactly as a normal elimination.
    fn resolve_focused_link(&mut self, orders: &[usize], identities: IdentitySet) {
        for &order in orders {
            let t = &mut self.thoughts[order];
            let ids = if t.focused {
                t.inferred.intersect(identities)
            } else {
                t.inferred.subtract(identities)
            };
            if ids.is_empty() && !t.reset {
                t.reset_inferences();
            } else {
                t.inferred = ids;
            }
        }
    }

    pub fn refresh_links(&mut self, s: &State) {
        let existing = std::mem::take(&mut self.links);
        for mut link in existing {
            if link.promised {
                let Some(id) = link.identities.only() else {
                    continue;
                };
                if link
                    .orders
                    .iter()
                    .any(|&o| self.identity(s, o, false, false) == Some(id))
                {
                    continue;
                }
                link.orders.retain(|&o| {
                    s.hands[s.deck[o].owner].contains(&o) && self.thoughts[o].possible.contains(id)
                });
                if let [o] = link.orders.as_slice() {
                    self.thoughts[*o].inferred =
                        self.thoughts[*o].inferred.intersect(link.identities);
                } else if !link.orders.is_empty() {
                    self.links.push(link);
                }
                continue;
            }
            if link.orders.iter().any(|&o| {
                !s.hands[s.deck[o].owner].contains(&o)
                    || self.identity(s, o, false, false).is_some()
                    || self.thoughts[o].possible.intersect(link.identities) != link.identities
            }) {
                continue;
            }
            if self.focused_link(&link.orders, link.identities) {
                self.resolve_focused_link(&link.orders, link.identities);
            } else if link
                .orders
                .iter()
                .all(|&o| self.thoughts[o].inferred.intersect(link.identities) == link.identities)
            {
                self.links.push(link);
            }
        }
        for (seat, hand) in s.hands.iter().enumerate() {
            if self.seat.is_some_and(|p| p != seat) {
                continue;
            }
            // find_links discovers groups in the original hand even as it
            // resolves them. A second member can subtract a promised face
            // from a sibling that was reset on the first visit.
            let mut focused_links = Vec::new();
            for &o in hand {
                let p = self.thoughts[o].inferred;
                if p.is_empty()
                    || p.len() > 3
                    || self.identity(s, o, false, false).is_some()
                    || self.links.iter().any(|l| l.orders.contains(&o))
                    || p.iter().all(|id| s.is_basic_trash(id))
                {
                    continue;
                }
                let linked: Vec<_> = hand
                    .iter()
                    .copied()
                    .filter(|&order| self.thoughts[order].inferred == p)
                    .collect();
                if linked.len() < 2 || linked.len() < p.len() {
                    continue;
                }
                if self.focused_link(&linked, p) {
                    focused_links.push((linked, p));
                } else {
                    self.links.push(Link {
                        orders: linked,
                        identities: p,
                        promised: false,
                    });
                }
            }
            for (linked, ids) in focused_links {
                self.resolve_focused_link(&linked, ids);
            }
        }
    }
}

#[derive(Clone)]
struct Projection {
    stacks: Vec<u8>,
    orders: [Option<u8>; 30],
    unknown: u64,
    played: u64,
}
impl Projection {
    fn score(&self) -> u32 {
        self.stacks.iter().map(|&n| u32::from(n)).sum::<u32>() + self.unknown.count_ones()
    }
}

pub(super) fn older_queued_finesse(s: &State, thoughts: &[Thought], order: usize) -> bool {
    let Some(turn) = thoughts[order].finesse else {
        return false;
    };
    let hand = &s.hands[s.deck[order].owner];
    hand.iter().enumerate().any(|(i, &o)| {
        let other = &thoughts[o];
        // All gentleman's-discard targets are marked maybe_layered in the
        // reference: the branch is entered with a nonempty target list.
        !s.deck[o].clued
            && (other.gd || other.called_to_play || other.finesse.is_some())
            && other.finesse.is_none_or(|older| older < turn)
            && hand[i + 1..].iter().any(|&right| !s.deck[right].clued)
    })
}

impl View {
    pub fn older_queued_finesse(&self, s: &State, order: usize) -> bool {
        older_queued_finesse(s, &self.thoughts, order)
    }

    pub fn playable(&self, s: &State, o: usize) -> bool {
        let t = &self.thoughts[o];
        if t.trash && t.possible.iter().any(|id| s.is_basic_trash(id)) {
            return false;
        }
        if t.assume_playable && t.possible.iter().any(|id| s.is_playable(id)) {
            return true;
        }
        if self.older_queued_finesse(s, o) {
            return false;
        }

        let unsafe_link = self.linked_orders & bit(o) != 0
            && (s.strikes == 2
                || s.endgame_turns.is_some()
                || t.possible.iter().any(|id| {
                    !s.is_basic_trash(id) && id.rank > s.stacks[id.suit_index as usize] + 1
                })
                || (t.focused && self.linked_orders != bit(o)));
        if unsafe_link {
            return false;
        }
        let p = t.possibilities();
        p.iter()
            .all(|id| s.is_playable(id) || (t.chop_moved && s.is_basic_trash(id)))
            && p.iter().any(|id| s.is_playable(id))
            && (s.deck[o].identity.is_none_or(|id| t.inferred.contains(id))
                || t.possible.len() == 1)
    }
    /// Identities saved before the clue from its giver's point of view.
    /// The focus's own links prevent its possible duplicates from eliminating it.
    pub fn saved_for_clue(&self, s: &State, focus: usize) -> IdentitySet {
        let linked = self
            .links
            .iter()
            .filter(|l| l.orders.contains(&focus))
            .fold(IdentitySet(0), |ids, l| ids.union(l.identities));
        s.hands
            .iter()
            .flatten()
            .copied()
            .filter_map(|order| {
                let card = &s.deck[order];
                if order == focus || !self.thoughts[order].touched(card.clued) {
                    return None;
                }
                self.identity(s, order, true, false).filter(|&id| {
                    card.identity.is_none_or(|face| face == id) && !linked.contains(id)
                })
            })
            .collect()
    }
    pub fn trash(&self, s: &State, o: usize) -> bool {
        let t = &self.thoughts[o];
        if t.trash {
            return true;
        }
        let linked = self.links.iter().any(|link| link.orders.contains(&o));
        let possibilities = if t.uncertain {
            t.possible
        } else {
            t.possibilities()
        };
        possibilities.iter().all(|id| {
            s.is_basic_trash(id)
                || (!linked
                    && s.hands.iter().flatten().copied().any(|other| {
                        other != o
                            && self.identity(s, other, true, false) == Some(id)
                            && s.deck[other].identity.is_none_or(|actual| actual == id)
                            && (s.deck[other].clued
                                || (!self.thoughts[other].uncertain
                                    && (self.thoughts[other].finesse.is_some()
                                        || self.thoughts[other].called_to_play)))
                    }))
        })
    }
    fn projection(
        &self,
        s: &State,
        ignore: u64,
        disproved: &[(usize, Identity)],
    ) -> (Projection, Vec<Vec<usize>>) {
        let mut projection = Projection {
            stacks: s.stacks.clone(),
            orders: [None; 30],
            unknown: 0,
            played: 0,
        };
        let mut done = IdentitySet(0);
        let mut duplicates = Vec::<(Identity, Vec<usize>)>::new();
        loop {
            let before = projection.played;
            for (p, hand) in s.hands.iter().enumerate() {
                for &o in hand {
                    let c = &s.deck[o];
                    let t = &self.thoughts[o];
                    if (!t.touched(c.clued) && !t.chop_moved)
                        || (ignore | self.linked_orders | projection.played) & bit(o) != 0
                    {
                        continue;
                    }
                    if t.possible.len() != 1
                        && c.identity.is_some_and(|id| !t.inferred.contains(id))
                    {
                        continue;
                    }
                    let delayed = |set: IdentitySet| {
                        let remaining = set.subtract(done);
                        !remaining.is_empty()
                            && remaining
                                .iter()
                                .all(|id| projection.stacks[id.suit_index as usize] + 1 == id.rank)
                    };
                    let linked_play = self
                        .play_links
                        .iter()
                        .any(|link| link.connected == o && link.orders & !projection.unknown == 0);
                    let blind_play = t.finesse.is_some()
                        && self
                            .identity(s, o, false, false)
                            .is_some_and(|id| delayed(IdentitySet::singleton(id)));
                    let viable = disproved
                        .iter()
                        .filter(|(focus, _)| *focus == o)
                        .fold(t.inferred, |ids, (_, id)| {
                            ids.subtract(IdentitySet::singleton(*id))
                        });
                    if !(delayed(t.possible) || delayed(viable) || linked_play || blind_play) {
                        continue;
                    }
                    let id = self.identity(s, o, true, self.seat == Some(p));
                    if self.seat.is_none() {
                        if id.is_some_and(|id| {
                            s.deck
                                .iter()
                                .filter(|c| c.order != o && c.identity == Some(id))
                                .count()
                                == usize::from(s.variant.copies(id))
                        }) {
                            continue;
                        }
                        if let Some(actual) = c.identity {
                            if !t.inferred.contains(actual) {
                                continue;
                            }
                            if let Some(existing) = orders(projection.unknown)
                                .find(|&n| s.deck[n].identity == Some(actual))
                            {
                                if let Some((_, ds)) =
                                    duplicates.iter_mut().find(|(id, _)| *id == actual)
                                {
                                    if !ds.contains(&o) {
                                        ds.push(o);
                                    }
                                } else {
                                    duplicates.push((actual, vec![existing, o]));
                                }
                                continue;
                            }
                        }
                    }
                    if let Some(id) = id {
                        let stack = &mut projection.stacks[id.suit_index as usize];
                        if *stack + 1 != id.rank {
                            continue;
                        }
                        *stack = id.rank;
                        projection.orders[index(id)] = Some(o as u8);
                        done = done.union(IdentitySet::singleton(id));
                    } else {
                        projection.unknown |= bit(o);
                        for link in &self.links {
                            if !link.promised
                                || !link.orders.contains(&o)
                                || !link
                                    .orders
                                    .iter()
                                    .all(|&n| projection.unknown & bit(n) != 0)
                            {
                                continue;
                            }
                            if let Some(id) = link.identities.only() {
                                let stack = &mut projection.stacks[id.suit_index as usize];
                                if *stack + 1 == id.rank {
                                    *stack = id.rank;
                                    done = done.union(IdentitySet::singleton(id));
                                }
                            }
                        }
                    }
                    projection.played |= bit(o);
                }
            }
            if before == projection.played {
                break;
            }
        }
        (
            projection,
            duplicates.into_iter().map(|(_, ds)| ds).collect(),
        )
    }
    pub fn update_stacks(&mut self, s: &State, disproved: &[(usize, Identity)]) {
        self.linked_orders = 0;
        for link in &self.links {
            let unknown: i32 = link
                .identities
                .iter()
                .map(|id| {
                    i32::from(s.variant.copies(id))
                        - i32::from(s.base_count(id))
                        - s.hands
                            .iter()
                            .flatten()
                            .filter(|&&o| self.identity(s, o, false, false) == Some(id))
                            .count() as i32
                })
                .sum();
            if link.orders.len() as i32 > unknown {
                self.linked_orders |= link.orders.iter().fold(0, |mask, &o| mask | bit(o));
            }
        }
        let (mut projection, duplicates) = self.projection(s, 0, disproved);
        for group in duplicates {
            let mut ignore = 0;
            for order in group {
                ignore |= bit(order);
                let (candidate, _) = self.projection(s, ignore, disproved);
                if candidate.score() > projection.score() {
                    projection = candidate;
                }
            }
        }
        self.hypo_stacks = projection.stacks;
        self.hypo_orders = projection.orders;
        self.hypo_plays = projection.played;
        self.unknown_plays = projection.unknown;
    }
    pub fn restore_after_reset(&mut self, order: usize, id: Identity) -> u64 {
        let stack = &mut self.hypo_stacks[id.suit_index as usize];
        *stack = (*stack).min(id.rank - 1);
        self.eliminated[self.variant.log_index(id)] &= !bit(order);
        self.restore(id)
    }
    pub fn restore(&mut self, id: Identity) -> u64 {
        let mut changed = 0;
        for order in orders(std::mem::take(&mut self.eliminated[self.variant.log_index(id)])) {
            let t = &mut self.thoughts[order];
            // Will 1.12.0 restores each recorded elimination on an unfocused
            // card. Its JS filter returns a predicate function, so possible
            // and info_lock do not restrict this inferred-only restoration.
            if !t.focused {
                t.inferred = t.inferred.union(IdentitySet::singleton(id));
                changed |= bit(order);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Event, Observation};

    #[test]
    fn hgroup_cross_eliminates_copies_after_a_focus_narrows_the_group() {
        let green_three = Identity { suit_index: 2, rank: 3 };
        let purple_three = Identity { suit_index: 4, rank: 3 };
        let pair: IdentitySet = [green_three, purple_three].into_iter().collect();
        let observation = Observation {
            opening: None,
            starting_seat: 0,
            variant: Variant::Base,
            level: 1,
            player_count: 3,
            hand_size: 5,
            seat: 2,
            events: vec![
                Event::Draw { player_index: 0, order: 0, suit_index: 2, rank: 3 },
                Event::Draw { player_index: 1, order: 1, suit_index: 2, rank: 3 },
                Event::Draw { player_index: 0, order: 2, suit_index: 4, rank: 3 },
            ],
        };
        let mut state = State::replay(&observation).unwrap();
        let mut common = View::new(observation.variant, None);
        for card in &mut state.deck {
            card.clued = true;
            common.thoughts.push(Thought::new(pair));
        }
        let focus = &mut common.thoughts[2];
        focus.focused = true;
        focus.inferred = IdentitySet::singleton(purple_three);

        common.good_touch(&state);

        // A focus eliminates purple from both cards. Their original group
        // still lets each holder eliminate the green copy in the other hand.
        for order in [0, 1] {
            assert!(common.thoughts[order].inferred.is_empty());
            assert_eq!(common.thoughts[order].possible, pair);
        }
        assert_eq!(common.thoughts[2].inferred.only(), Some(purple_three));
    }

    #[test]
    fn a_cross_elimination_supplies_the_other_known_connector_before_resolution() {
        let red_three = Identity { suit_index: 0, rank: 3 };
        let red_four = Identity { suit_index: 0, rank: 4 };
        let pair: IdentitySet = [red_three, red_four].into_iter().collect();
        let observation = Observation {
            opening: None,
            starting_seat: 0,
            variant: Variant::Black5,
            level: 3,
            player_count: 2,
            hand_size: 5,
            seat: 0,
            events: vec![
                Event::Draw { player_index: 0, order: 0, suit_index: -1, rank: -1 },
                Event::Draw { player_index: 1, order: 1, suit_index: 0, rank: 3 },
            ],
        };
        let mut state = State::replay(&observation).unwrap();
        let mut common = View::new(observation.variant, None);
        for card in &mut state.deck {
            card.clued = true;
            common.thoughts.push(Thought::new(pair));
        }
        common.thoughts[0].focused = true;
        common.good_touch(&state);
        assert_eq!(common.thoughts[0].inferred.only(), Some(red_four));
        assert_eq!(common.thoughts[1].inferred.only(), Some(red_three));
    }

    #[test]
    fn newly_visible_five_leaves_a_pair_of_spent_ones() {
        let red_one = Identity {
            suit_index: 0,
            rank: 1,
        };
        let blue_one = Identity {
            suit_index: 3,
            rank: 1,
        };
        let yellow_five = Identity {
            suit_index: 1,
            rank: 5,
        };
        let green_two = Identity {
            suit_index: 2,
            rank: 2,
        };
        let observation = Observation {
            opening: None,
            starting_seat: 0,
            variant: Variant::Base,
            level: 5,
            player_count: 2,
            hand_size: 5,
            seat: 0,
            events: [
                (0, None),
                (0, None),
                (1, Some(green_two)),
                (1, Some(yellow_five)),
            ]
            .into_iter()
            .enumerate()
            .map(|(order, (player_index, id))| Event::Draw {
                order,
                player_index,
                suit_index: id.map_or(-1, |face| face.suit_index as i8),
                rank: id.map_or(-1, |face| face.rank as i8),
            })
            .collect(),
        };
        let mut state = State::replay(&observation).unwrap();
        for one in [red_one, blue_one] {
            state.stacks[usize::from(one.suit_index)] = 1;
            state.discard_stacks[usize::from(one.suit_index)][0] = 1;
        }
        let pair: IdentitySet = [red_one, blue_one, yellow_five].into_iter().collect();
        let other: IdentitySet = [blue_one, green_two, yellow_five].into_iter().collect();
        let mut me = View::new(Variant::Base, Some(0));
        me.thoughts = vec![
            Thought::new(pair),
            Thought::new(pair),
            Thought::new(other),
            Thought::new(IdentitySet::all(Variant::Base)),
        ];
        me.card_elim(&state);
        assert_eq!(
            me.thoughts[0].possible,
            [red_one, blue_one].into_iter().collect()
        );
        assert_eq!(me.thoughts[1].possible, me.thoughts[0].possible);
        assert!(!me.thoughts[2].possible.contains(blue_one));
    }
}

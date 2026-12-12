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
    pub unknown_plays: u64,
    pub hypo_plays: u64,
    pub linked_orders: u64,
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

#[derive(Default)]
struct Certain {
    cards: [u64; 30],
    unknown_to: [u8; 30],
}

impl View {
    pub fn new(variant: Variant, seat: Option<usize>) -> Self {
        Self {
            seat,
            thoughts: vec![],
            all_possible: IdentitySet::all(variant),
            links: vec![],
            play_links: vec![],
            hypo_stacks: vec![0; variant.suits()],
            unknown_plays: 0,
            hypo_plays: 0,
            linked_orders: 0,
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
                (!symmetric && self.seat.is_some() && self.seat != Some(s.deck[o].owner))
                    .then_some(s.deck[o].identity)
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
    fn certain(&self, s: &State) -> Certain {
        let mut known = Certain::default();
        for &o in s.hands.iter().flatten() {
            if let Some(id) = self.identity(s, o, false, self.seat.is_none()) {
                known.cards[index(id)] |= bit(o);
                if self.thoughts[o].possible.len() > 1 {
                    known.unknown_to[index(id)] |= 1 << s.deck[o].owner;
                }
            }
        }
        known
    }
    fn remove(&mut self, o: usize, id: Identity) -> bool {
        let t = &mut self.thoughts[o];
        if !t.possible.contains(id) || t.possible.len() <= 1 {
            return false;
        }
        let mask = IdentitySet::singleton(id);
        t.possible = t.possible.subtract(mask);
        t.inferred = t.inferred.subtract(mask);
        if t.inferred.is_empty() && !t.reset {
            t.reset_inferences();
        }
        true
    }
    fn update(&mut self, s: &State, certain: &Certain, id: Identity, exclude: u8) -> bool {
        let i = index(id);
        let mut changed = false;
        let excluded = certain.unknown_to[i] | exclude;
        for (seat, hand) in s.hands.iter().enumerate() {
            if excluded & (1 << seat) != 0 {
                continue;
            }
            for &o in hand {
                if certain.cards[i] & bit(o) == 0 {
                    changed |= self.remove(o, id);
                }
            }
        }
        changed
    }
    fn empty_deck(&mut self, s: &State) -> bool {
        if self.seat.is_some() || s.cards_left > 0 {
            return false;
        }
        let mut changed = false;
        for id in IdentitySet::all(s.variant).iter() {
            let mut seen = s.base_count(id);
            let mut holders = 0u8;
            let mut unknown = 0u8;
            for (p, hand) in s.hands.iter().enumerate() {
                for &o in hand {
                    let known = s.deck[o]
                        .identity
                        .or_else(|| self.thoughts[o].possible.only());
                    if known == Some(id) {
                        holders |= 1 << p;
                        seen += 1;
                    } else if known.is_none() {
                        unknown |= 1 << p;
                    }
                }
            }
            if seen != id.copies() {
                holders |= unknown;
            }
            for (p, hand) in s.hands.iter().enumerate() {
                if holders & (1 << p) == 0 {
                    for &o in hand {
                        changed |= self.remove(o, id);
                    }
                }
            }
        }
        changed
    }
    /// A subset of slots may contain all unaccounted copies of its collective possibilities.
    /// Owners within the subset cannot infer each other's copy without a visible witness.
    #[allow(clippy::too_many_arguments)]
    fn cross(
        &mut self,
        s: &State,
        certain: &Certain,
        candidates: &[usize],
        included: u64,
        ids: IdentitySet,
        certains: u64,
        at: usize,
    ) -> bool {
        let copies: i32 = ids
            .iter()
            .map(|id| i32::from(id.copies() - s.base_count(id)))
            .sum();
        let needed = copies - (certains & !included).count_ones() as i32;
        let size = included.count_ones() as i32;
        if needed > size + (candidates.len() - at) as i32 {
            return false;
        }
        if size >= 2 && size == needed {
            let mut changed = false;
            let mut excluded = 0u8;
            let mut groups = [0u64; 30];
            for o in orders(included) {
                excluded |= 1 << s.deck[o].owner;
                if let Some(id) = s.deck[o]
                    .identity
                    .or_else(|| self.identity(s, o, false, false))
                {
                    groups[index(id)] |= bit(o);
                }
            }
            for id in ids.iter() {
                let i = index(id);
                let group = groups[i];
                if group != 0
                    && (group | certain.cards[i]).count_ones()
                        >= u32::from(id.copies() - s.base_count(id))
                {
                    let owners = orders(group).fold(0, |mask, o| mask | (1 << s.deck[o].owner));
                    changed |= self.update(s, certain, id, owners);
                }
                changed |= self.update(s, certain, id, excluded);
            }
            if changed {
                return true;
            }
        }
        let Some(&next) = candidates.get(at) else {
            return false;
        };
        let poss = self.thoughts[next].possible;
        let next_certain = poss
            .subtract(ids)
            .iter()
            .fold(certains, |set, id| set | certain.cards[index(id)]);
        self.cross(
            s,
            certain,
            candidates,
            included | bit(next),
            ids.union(poss),
            next_certain,
            at + 1,
        ) || self.cross(s, certain, candidates, included, ids, certains, at + 1)
    }
    pub fn card_elim(&mut self, s: &State) {
        // A draw can strip the last useful face from two still-ambiguous
        // slots. They remain a valid naked pair for this elimination pass.
        let mut candidates: Vec<_> = s
            .hands
            .iter()
            .flatten()
            .copied()
            .filter(|&o| {
                let p = self.thoughts[o].possible;
                p.len() > 1
                    && (p.len() < 5 || s.deck[o].clued)
                    && p.iter().any(|id| !s.is_basic_trash(id))
            })
            .collect();
        loop {
            candidates.retain(|&order| self.thoughts[order].possible.len() > 1);
            let certain = self.certain(s);
            let mut changed = false;
            for id in IdentitySet::all(s.variant).iter() {
                let i = index(id);
                if u32::from(s.base_count(id)) + certain.cards[i].count_ones()
                    == u32::from(id.copies())
                {
                    self.all_possible = self.all_possible.subtract(IdentitySet::singleton(id));
                    changed |= self.update(s, &certain, id, 0);
                }
            }
            if changed {
                continue;
            }
            if (candidates.len() < 2
                || !self.cross(s, &certain, &candidates, 0, IdentitySet(0), 0, 0))
                && !self.empty_deck(s)
            {
                break;
            }
        }
    }

    pub fn good_touch(&mut self, s: &State) {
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
                        matched[index(id)] |= bit(o);
                        if self.identity(s, o, false, false) == Some(id) || self.thoughts[o].focused
                        {
                            hard[index(id)] |= bit(o);
                        }
                    }
                }
            }
            let mut changed = false;
            let mut queue: Vec<_> = IdentitySet::all(s.variant)
                .subtract(processed)
                .iter()
                .collect();
            let mut next = 0;
            while let Some(&id) = queue.get(next) {
                next += 1;
                let i = index(id);
                let all = matched[i];
                if s.is_basic_trash(id) || all == 0 {
                    continue;
                }
                let too_many =
                    u32::from(s.base_count(id)) + all.count_ones() > u32::from(id.copies());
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
                            == u32::from(id.copies())
                }) {
                    continue;
                }
                for &o in &candidates {
                    let t = &self.thoughts[o];
                    let holder = s.deck[o].owner;
                    if (matches | protected_orders) & bit(o) != 0 || !t.inferred.contains(id) {
                        continue;
                    }
                    let visible = orders(matches)
                        .any(|m| s.deck[m].identity.is_none_or(|a| a == id))
                        && u32::from(s.base_count(id)) + matches.count_ones()
                            >= u32::from(id.copies());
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
                    if t.finesse
                        .is_some_and(|turn| turn != 0 && s.turn.saturating_sub(turn) <= 1)
                    {
                        self.thoughts[o].certain_finessed = true;
                        protected_orders |= bit(o);
                        continue;
                    }
                    if t.finesse.is_some()
                        && holder == s.seat
                        && !orders(matches).any(|m| self.thoughts[m].focused)
                    {
                        protected_orders |= bit(o);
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
            if !changed {
                break;
            }
        }
        if self.seat.is_none() {
            self.cross_good_touch(s);
        }
    }

    fn cross_good_touch(&mut self, s: &State) {
        let mut groups = Vec::<(IdentitySet, Vec<usize>)>::new();
        for &o in s.hands.iter().flatten() {
            let p = self.thoughts[o].inferred;
            if self.thoughts[o].touched(s.deck[o].clued) && (2..5).contains(&p.len()) {
                if let Some((_, orders)) = groups.iter_mut().find(|(ids, _)| *ids == p) {
                    orders.push(o);
                } else {
                    groups.push((p, vec![o]));
                }
            }
        }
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
                    if s.is_critical(id) || !asymmetric {
                        self.thoughts[o].inferred = self.thoughts[o]
                            .inferred
                            .subtract(IdentitySet::singleton(id));
                    }
                }
            }
        }
    }

    /// Identical inferences in one hand form a link until a single member
    /// becomes focused. The focus is then the promised identity and its
    /// siblings lose it, handling a reset exactly as a normal elimination.
    fn resolve_focused_link(&mut self, orders: &[usize], identities: IdentitySet) -> bool {
        if identities.len() != 1
            || orders.iter().filter(|&&o| self.thoughts[o].focused).count() != 1
        {
            return false;
        }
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
        true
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
            if !self.resolve_focused_link(&link.orders, link.identities)
                && link.orders.iter().all(|&o| {
                    self.thoughts[o].inferred.intersect(link.identities) == link.identities
                })
            {
                self.links.push(link);
            }
        }
        for (seat, hand) in s.hands.iter().enumerate() {
            if self.seat.is_some_and(|p| p != seat) {
                continue;
            }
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
                    .filter(|&n| self.thoughts[n].inferred == p)
                    .collect();
                if linked.len() < 2 || linked.len() < p.len() {
                    continue;
                }
                if !self.resolve_focused_link(&linked, p) {
                    self.links.push(Link {
                        orders: linked,
                        identities: p,
                        promised: false,
                    });
                }
            }
        }
    }
}

#[derive(Clone)]
struct Projection {
    stacks: Vec<u8>,
    unknown: u64,
    played: u64,
}
impl Projection {
    fn score(&self) -> u32 {
        self.stacks.iter().map(|&n| u32::from(n)).sum::<u32>() + self.unknown.count_ones()
    }
}

impl View {
    pub fn older_queued_finesse(&self, s: &State, order: usize) -> bool {
        let Some(turn) = self.thoughts[order].finesse else {
            return false;
        };
        let hand = &s.hands[s.deck[order].owner];
        hand.iter().enumerate().any(|(i, &o)| {
            let other = &self.thoughts[o];
            // All gentleman's-discard targets are marked maybe_layered in the
            // reference: the branch is entered with a nonempty target list.
            !s.deck[o].clued
                && (other.gd || other.called_to_play || other.finesse.is_some())
                && other.finesse.is_none_or(|older| older < turn)
                && hand[i + 1..].iter().any(|&right| !s.deck[right].clued)
        })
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
                                == usize::from(id.copies())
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
                    i32::from(id.copies())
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
        self.hypo_plays = projection.played;
        self.unknown_plays = projection.unknown;
    }
    pub fn restore_after_reset(&mut self, order: usize, id: Identity) {
        let stack = &mut self.hypo_stacks[id.suit_index as usize];
        *stack = (*stack).min(id.rank - 1);
        self.eliminated[index(id)] &= !bit(order);
        self.restore(id);
    }
    pub fn restore(&mut self, id: Identity) {
        for order in orders(std::mem::take(&mut self.eliminated[index(id)])) {
            let t = &mut self.thoughts[order];
            if !t.focused
                && t.possible.contains(id)
                && t.info_lock.is_none_or(|set| set.contains(id))
            {
                t.inferred = t.inferred.union(IdentitySet::singleton(id));
            }
        }
    }
}

use super::{Action, Card, Clue, ClueRecord, Event, Identity, IdentitySet, Observation, Opening, Variant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub variant: Variant,
    pub level: u8,
    pub seat: usize,
    pub hand_size: usize,
    /// Hands are newest first, deck slots are in permanent draw order.
    pub hands: Vec<Vec<usize>>,
    pub deck: Vec<Card>,
    /// Initial simulator assignments affect the physical arrangement, while
    /// the observer's existing player models retain their original notes.
    assigned_for_search: u64,
    pub opening: Option<Opening>,
    #[cfg(feature = "upstream-fixtures")]
    diagnostic_opening_deferred: bool,
    pub starting_seat: usize,
    pub current_player: usize,
    pub clue_tokens: i16,
    /// Only the clue finder can enable fictitious clues for evaluating
    /// an order chop move or scream when no clue can actually be given.
    pub(crate) project_unavailable_clues: bool,
    pub strikes: u8,
    pub cards_left: usize,
    pub endgame_turns: Option<usize>,
    pub turn: usize,
    pub stacks: Vec<u8>,
    pub discard_stacks: Vec<[u8; 5]>,
    pub max_ranks: Vec<u8>,
    pub history: Vec<Event>,
    known_copies: Vec<[u8; 5]>,
    phase: Phase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Deal,
    Act,
    Replace,
    Advance,
}

impl State {
    pub fn new(observation: &Observation) -> Result<Self, String> {
        let Observation {
            variant,
            level,
            player_count,
            hand_size,
            seat,
            starting_seat,
            ..
        } = *observation;
        let invalid_start = starting_seat >= player_count;
        #[cfg(feature = "upstream-fixtures")]
        let invalid_start = invalid_start && !crate::engine::fixture::allows_unseated_inspection();
        if !(2..=6).contains(&player_count) || seat >= player_count || invalid_start
        {
            return Err("invalid table or observer".into());
        }
        // HAND_SIZE and the oneLessCard / oneExtraCard options in upstream State.
        let normal_hand_size = super::normal_hand_size(player_count)?;
        if hand_size.abs_diff(normal_hand_size) > 1 {
            return Err("unsupported hand size".into());
        }
        if !(1..=14).contains(&level) {
            return Err("unsupported H-Group level".into());
        }
        if let Some(board) = &observation.opening {
            board.validate(variant, hand_size * player_count)?;
        }
        let suits = variant.suits();
        Ok(Self {
            variant,
            level,
            seat,
            hand_size,
            hands: vec![Vec::new(); player_count],
            deck: Vec::new(),
            assigned_for_search: 0,
            opening: observation.opening.clone(),
            #[cfg(feature = "upstream-fixtures")]
            diagnostic_opening_deferred: false,
            starting_seat,
            current_player: starting_seat,
            clue_tokens: 8,
            project_unavailable_clues: false,
            strikes: 0,
            cards_left: variant.deck_size(),
            endgame_turns: None,
            turn: 0,
            stacks: vec![0; suits],
            discard_stacks: vec![[0; 5]; suits],
            max_ranks: vec![5; suits],
            history: vec![],
            known_copies: vec![[0; 5]; suits],
            phase: Phase::Deal,
        })
    }

    pub fn opening_count(&self, id: Identity) -> u8 {
        self.opening.as_ref().map_or(0, |board| board.count(id))
    }

    fn completing_initial_deal(&self, event: &Event) -> bool {
        matches!(event, Event::Draw { .. })
            && self.phase == Phase::Deal
            && self.deck.len() + 1 == self.hand_size * self.player_count()
    }

    /// test-utils deals into a clean board. Draw-time elimination must see
    /// that board even on the last card, before installing stacks or notes.
    pub(crate) fn defer_opening(&mut self, event: &Event) -> Option<Opening> {
        if !self.completing_initial_deal(event) {
            return None;
        }
        #[cfg(feature = "upstream-fixtures")]
        { self.diagnostic_opening_deferred = true; }
        self.opening.take()
    }

    pub(crate) fn install_deferred_opening(&mut self, pending: Option<Opening>) -> Result<(), String> {
        if let Some(board) = pending {
            self.opening = Some(board);
            self.finish_opening()?;
        }
        #[cfg(feature = "upstream-fixtures")]
        if std::mem::take(&mut self.diagnostic_opening_deferred) {
            crate::engine::fixture::apply_board(self)?;
        }
        Ok(())
    }

    fn finish_opening(&mut self) -> Result<(), String> {
        let Some(board) = &self.opening else { return Ok(()) };
        self.stacks.clone_from(&board.stacks);
        self.discard_stacks.clone_from(&board.discards);
        self.strikes = board.strikes;
        self.clue_tokens = i16::from(board.clue_tokens);
        for id in IdentitySet::all(self.variant).iter() {
            let suit = usize::from(id.suit_index);
            let rank = usize::from(id.rank - 1);
            let spent = board.count(id);
            let copies = self.variant.copies(id);
            self.known_copies[suit][rank] += spent;
            if self.known_copies[suit][rank] > copies {
                return Err("visible hand contradicts opening board".into());
            }
            self.cards_left -= usize::from(spent);
            if board.discards[suit][rank] == copies {
                self.max_ranks[suit] = self.max_ranks[suit].min(id.rank - 1);
            }
        }
        for pre in &board.pre_clues {
            let card = self.deck.get_mut(pre.order).ok_or("preClues order outside initial hands")?;
            let mut possible = IdentitySet::all(self.variant);
            for hint in &pre.clues {
                if !hint.clue.valid_in(self.variant) || hint.giver >= self.hands.len() || hint.giver == card.owner {
                    return Err("invalid preClues hint".into());
                }
                possible = possible.intersect(hint.clue.possibilities(self.variant));
                card.clues.push(ClueRecord {
                    clue: hint.clue,
                    giver: hint.giver,
                    // Normal clues start at turn 1. Fixture clues precede all of them.
                    turn: 0,
                });
            }
            if possible.is_empty() || card.identity.is_some_and(|id| !possible.contains(id)) {
                return Err("preClues contradicts the card".into());
            }
            card.clued = true;
            card.possible = card.possible.intersect(possible);
            if card.possible.is_empty() {
                return Err("contradictory opening clues".into());
            }
        }
        if board.chop_moved.iter().any(|&order| order >= self.deck.len()) {
            return Err("chopMoved order outside initial hands".into());
        }
        if self.cards_left == 0 { self.endgame_turns = Some(self.player_count()) }
        Ok(())
    }

    pub fn replay(observation: &Observation) -> Result<Self, String> {
        let mut state = Self::new(observation)?;
        for (index, event) in observation.events.iter().enumerate() {
            state
                .apply(event)
                .map_err(|error| format!("event {index}: {error}"))?;
        }
        Ok(state)
    }

    pub fn player_count(&self) -> usize {
        self.hands.len()
    }
    pub fn next_player(&self, player: usize) -> usize {
        (player + 1) % self.player_count()
    }
    pub fn score(&self) -> u8 {
        self.stacks.iter().sum()
    }
    pub fn max_score(&self) -> u8 {
        self.max_ranks.iter().sum()
    }
    pub fn pace(&self) -> i32 {
        self.score() as i32 + self.cards_left as i32 + self.player_count() as i32
            - self.max_score() as i32
    }
    pub fn in_endgame(&self) -> bool {
        self.pace() < self.player_count() as i32
    }
    pub fn ended(&self) -> bool {
        self.strikes >= 3
            || self.endgame_turns == Some(0)
            || self.score() as usize == self.variant.suits() * 5
    }
    pub fn is_playable(&self, id: Identity) -> bool {
        self.stacks[id.suit_index as usize] + 1 == id.rank
    }
    pub fn is_basic_trash(&self, id: Identity) -> bool {
        id.rank <= self.stacks[id.suit_index as usize]
            || id.rank > self.max_ranks[id.suit_index as usize]
    }
    pub fn base_count(&self, id: Identity) -> u8 {
        self.discard_stacks[id.suit_index as usize][id.rank as usize - 1]
            + u8::from(self.stacks[id.suit_index as usize] >= id.rank)
    }
    pub fn is_critical(&self, id: Identity) -> bool {
        !self.is_basic_trash(id) && self.base_count(id) + 1 == self.variant.copies(id)
    }

    pub fn touched(&self, target: usize, clue: Clue) -> Vec<usize> {
        self.hands[target]
            .iter()
            .copied()
            .filter(|&order| {
                self.deck[order]
                    .identity
                    .is_some_and(|id| clue.matches_in(self.variant, id))
            })
            .collect()
    }

    /// Legal moves in the actor's view; a non-actor view cannot supply their legal clues.
    pub fn legal_actions(&self) -> Vec<Action> {
        if self.phase != Phase::Act || self.current_player != self.seat || self.ended() {
            return vec![];
        }
        let mut moves = Vec::new();
        for &order in &self.hands[self.current_player] {
            moves.push(Action::play(order));
            if self.clue_tokens < 8 {
                moves.push(Action::discard(order));
            }
        }
        if self.clue_tokens <= 0 {
            return moves;
        }
        for target in 0..self.player_count() {
            if target == self.current_player {
                continue;
            }
            for clue in self.variant.clues() {
                if !self.touched(target, clue).is_empty() {
                    moves.push(Action::clue(target, clue));
                }
            }
        }
        moves
    }

    fn record_identity(&mut self, id: Identity) -> Result<(), String> {
        if !id.valid(self.variant) {
            return Err("invalid identity".into());
        }
        let seen = &mut self.known_copies[id.suit_index as usize][id.rank as usize - 1];
        if *seen >= self.variant.copies(id) {
            return Err("observed too many copies of identity".into());
        }
        *seen += 1;
        Ok(())
    }

    /// Reconstruct the interpreter at a previous turn using an identity that has
    /// since become public. This is only used inside a replay up to its reveal.
    pub(crate) fn identify_for_rewind(&mut self, order: usize, id: Identity) -> Result<(), String> {
        let card = self.deck.get(order).ok_or("rewind precedes draw")?;
        if card.identity.is_none() {
            self.record_identity(id)?;
            self.deck[order].identity = Some(id);
        } else if card.identity != Some(id) {
            return Err("inconsistent rewind identity".into());
        }
        Ok(())
    }

    pub(crate) fn assign_for_search(&mut self, order: usize, id: Identity) -> Result<(), String> {
        let was_hidden = self
            .deck
            .get(order)
            .is_some_and(|card| card.identity.is_none());
        self.identify_for_rewind(order, id)?;
        if was_hidden {
            self.assigned_for_search |= 1 << order;
        }
        Ok(())
    }

    /// The physical branch deck includes our hypothesised hidden hand. Player
    /// notes retain the face, if any, visible when that order was drawn.
    pub(crate) fn observed_face(&self, order: usize) -> Option<Identity> {
        (self.assigned_for_search & (1 << order) == 0)
            .then_some(self.deck[order].identity)
            .flatten()
    }

    /// Hand off a search branch after the projected clue or replacement.
    pub(crate) fn project_endgame_actor(&mut self, actor: usize) {
        self.current_player = actor;
        self.phase = Phase::Act;
    }

    /// The solver acknowledges a play/discard on the acting player's index
    /// before dealing the projected replacement. Revealed branch assignments
    /// belong only to this hypothetical state.
    pub(crate) fn apply_search_event(&mut self, event: &Event) -> Result<(), String> {
        match *event {
            Event::Turn {
                num,
                current_player_index,
            } => {
                if num != self.turn || current_player_index != self.current_player {
                    return Err("inconsistent projected turn".into());
                }
                self.turn = num + 1;
                self.history.push(event.clone());
                Ok(())
            }
            Event::Draw {
                player_index,
                order,
                suit_index,
                rank,
            } if player_index == self.seat => {
                let id = Identity {
                    suit_index: suit_index as u8,
                    rank: rank as u8,
                };
                self.apply(&Event::Draw {
                    player_index,
                    order,
                    suit_index: -1,
                    rank: -1,
                })?;
                self.identify_for_rewind(order, id)
            }
            _ => self.apply(event),
        }
    }

    fn after_action(&mut self, replaced: bool) {
        if let Some(turns) = &mut self.endgame_turns {
            *turns -= 1;
        }
        self.phase = if !replaced && self.cards_left > 0 {
            Phase::Replace
        } else {
            Phase::Advance
        };
    }
    fn check_actor(&self, actor: usize) -> Result<(), String> {
        if self.phase != Phase::Act || self.current_player != actor || self.ended() {
            return Err("action outside actor's turn".into());
        }
        Ok(())
    }
    pub(crate) fn check_clue(
        &self,
        giver: usize,
        target: usize,
        clue: Clue,
        list: &[usize],
    ) -> Result<(), String> {
        self.check_actor(giver)?;
        if self.clue_tokens <= 0 && !self.project_unavailable_clues
            || !clue.valid_in(self.variant)
            || target >= self.player_count()
            || target == giver
        {
            return Err("invalid clue".into());
        }
        let hand = &self.hands[target];
        if list
            .iter()
            .enumerate()
            .any(|(i, order)| !hand.contains(order) || list[..i].contains(order))
        {
            return Err("invalid touched orders".into());
        }
        Ok(())
    }
    /// All checks for an event precede its mutation, so a failed replay step is retryable.
    pub fn apply(&mut self, event: &Event) -> Result<(), String> {
        if self.opening.is_some() && self.completing_initial_deal(event) {
            // The final face and the preset board must be valid together.
            let mut next = self.clone();
            next.apply_event(event, false)?;
            *self = next;
            return Ok(());
        }
        self.apply_event(event, false)
    }

    /// During a lookahead, no actual replacement card has been drawn yet.
    pub(crate) fn apply_hypothetical(&mut self, event: &Event) -> Result<(), String> {
        self.apply_event(event, true)
    }

    fn apply_event(&mut self, event: &Event, hypothetical: bool) -> Result<(), String> {
        match *event {
            Event::Draw {
                player_index,
                order,
                suit_index,
                rank,
            } => {
                if player_index >= self.player_count()
                    || self.hands[player_index].len() >= self.hand_size
                    || self.cards_left == 0
                    || order != self.deck.len()
                {
                    return Err("invalid draw order or hand".into());
                }
                if self.phase != Phase::Deal
                    && !(self.phase == Phase::Replace && self.current_player == player_index)
                {
                    return Err("draw outside deal or replacement".into());
                }
                let identity = if player_index == self.seat {
                    if (suit_index, rank) != (-1, -1) {
                        return Err("observer's draw must be hidden".into());
                    }
                    None
                } else if hypothetical && (suit_index, rank) == (-1, -1) {
                    None
                } else {
                    let id = Identity {
                        suit_index: suit_index as u8,
                        rank: rank as u8,
                    };
                    self.record_identity(id)?;
                    Some(id)
                };
                self.deck.push(Card {
                    order,
                    owner: player_index,
                    identity,
                    possible: IdentitySet::all(self.variant),
                    clued: false,
                    clues: vec![],
                    drawn_turn: self.turn,
                });
                self.hands[player_index].insert(0, order);
                self.cards_left -= 1;
                if self.cards_left == 0 {
                    self.endgame_turns = Some(self.player_count());
                }
                if self.phase == Phase::Replace {
                    self.phase = Phase::Advance;
                } else if self.deck.len() == self.hand_size * self.player_count() {
                    self.finish_opening()?;
                    #[cfg(feature = "upstream-fixtures")]
                    if !self.diagnostic_opening_deferred {
                        crate::engine::fixture::apply_board(self)?;
                    }
                    self.phase = Phase::Act;
                    self.turn = 1;
                }
            }
            Event::Play {
                player_index,
                order,
                suit_index,
                rank,
            }
            | Event::Discard {
                player_index,
                order,
                suit_index,
                rank,
                ..
            } => {
                self.check_actor(player_index)?;
                let slot = self.hands[player_index]
                    .iter()
                    .position(|&held| held == order)
                    .ok_or("revealed card outside hand")?;
                let id = Identity { suit_index, rank };
                let card = &self.deck[order];
                if !id.valid(self.variant)
                    || !card.possible.contains(id)
                    || card.identity.is_some_and(|known| known != id)
                {
                    return Err("reveal conflicts with observed card".into());
                }
                let played = matches!(event, Event::Play { .. });
                let failed = matches!(event, Event::Discard { failed: true, .. });
                if played && !self.is_playable(id) || failed && self.is_playable(id) {
                    return Err("inconsistent play result".into());
                }
                if !played && !failed && self.clue_tokens == 8 {
                    return Err("discard at full clues".into());
                }
                if card.identity.is_none() {
                    self.record_identity(id)?;
                }
                self.deck[order].identity = Some(id);
                self.deck[order].possible = IdentitySet::singleton(id);
                self.hands[player_index].remove(slot);
                self.assigned_for_search &= !(1 << order);
                if played {
                    self.stacks[suit_index as usize] = rank;
                    if rank == 5 {
                        self.clue_tokens = (self.clue_tokens + 1).min(8);
                    }
                } else {
                    let discarded =
                        &mut self.discard_stacks[suit_index as usize][rank as usize - 1];
                    *discarded += 1;
                    if *discarded == self.variant.copies(id) {
                        self.max_ranks[suit_index as usize] =
                            self.max_ranks[suit_index as usize].min(rank - 1);
                    }
                    if failed {
                        self.strikes += 1;
                    } else {
                        self.clue_tokens += 1;
                    }
                }
                self.after_action(false);
            }
            Event::Clue {
                giver,
                target,
                clue,
                ref list,
            } => {
                self.check_clue(giver, target, clue, list)?;
                let hand = &self.hands[target];
                let matches = clue.possibilities(self.variant);
                let mut updates = Vec::with_capacity(hand.len());
                for &order in hand {
                    let touched = list.contains(&order);
                    let card = &self.deck[order];
                    let possible = if touched {
                        card.possible.intersect(matches)
                    } else {
                        card.possible.subtract(matches)
                    };
                    if possible.is_empty() || card.identity.is_some_and(|id| !possible.contains(id))
                    {
                        return Err("clue contradicts observed card".into());
                    }
                    updates.push((order, touched, possible));
                }
                for (order, touched, possible) in updates {
                    let card = &mut self.deck[order];
                    card.possible = possible;
                    if touched {
                        card.clued = true;
                        card.clues.push(ClueRecord {
                            clue,
                            giver,
                            turn: self.turn,
                        });
                    }
                }
                self.clue_tokens -= 1;
                self.after_action(true);
            }
            Event::Turn {
                num,
                current_player_index,
            } => {
                if self.phase != Phase::Advance && !(self.phase == Phase::Replace && self.ended())
                    || current_player_index != self.next_player(self.current_player)
                    || num != self.turn
                {
                    return Err("inconsistent turn boundary".into());
                }
                self.turn = num + 1;
                self.current_player = current_player_index;
                self.phase = Phase::Act;
            }
        }
        self.history.push(event.clone());
        Ok(())
    }
}

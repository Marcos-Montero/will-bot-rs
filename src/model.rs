//! Seat-scoped game state and the Finesse H-Group observation protocol.
//! Adapted from Will-Bot 1.12.0 (GPL-3.0). Orders identify physical copies throughout a game.

use serde::{Deserialize, Serialize};

mod state;
pub use state::State;

mod catalog;
mod descriptor;
mod variant;
pub use descriptor::Descriptor;
pub use variant::{SuitKind, Variant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub suit_index: u8,
    pub rank: u8,
}

impl Identity {
    /// Standard suit multiplicity. For a physical deck use `Variant::copies`.
    pub fn copies(self) -> u8 {
        match self.rank {
            1 => 3,
            2..=4 => 2,
            5 => 1,
            _ => 0,
        }
    }
    fn valid(self, variant: Variant) -> bool {
        usize::from(self.suit_index) < variant.suits() && (1..=5).contains(&self.rank)
    }
}

/// The same bit layout as upstream IdentitySet.value, including the sixth suit.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct IdentitySet(pub u32);

impl IdentitySet {
    pub fn all(variant: Variant) -> Self {
        Self((1 << (5 * variant.suits())) - 1)
    }
    pub fn singleton(id: Identity) -> Self {
        if !id.valid(Variant::Rainbow) {
            return Self(0);
        }
        Self(1 << (id.suit_index * 5 + id.rank - 1))
    }
    pub fn contains(self, id: Identity) -> bool {
        self.0 & Self::singleton(id).0 != 0
    }
    pub fn len(self) -> usize {
        self.0.count_ones() as usize
    }
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
    pub fn intersect(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
    pub fn subtract(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
    pub fn only(self) -> Option<Identity> {
        if self.len() == 1 {
            self.iter().next()
        } else {
            None
        }
    }
    pub fn iter(self) -> impl Iterator<Item = Identity> {
        let mut bits = self.0;
        std::iter::from_fn(move || {
            if bits == 0 {
                return None;
            }
            let index = bits.trailing_zeros() as u8;
            bits &= bits - 1;
            Some(Identity {
                suit_index: index / 5,
                rank: index % 5 + 1,
            })
        })
    }
}

impl FromIterator<Identity> for IdentitySet {
    fn from_iter<I: IntoIterator<Item = Identity>>(ids: I) -> Self {
        ids.into_iter()
            .fold(Self(0), |set, id| set.union(Self::singleton(id)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Clue {
    #[serde(rename = "type")]
    pub kind: u8,
    pub value: u8,
}

impl Clue {
    /// Compatibility with the original five-colour Base/Rainbow protocol.
    pub fn valid(self) -> bool {
        self.valid_in(Variant::Rainbow)
    }

    pub fn valid_in(self, variant: Variant) -> bool {
        match self.kind {
            0 => self.value < variant.colour_count(),
            1 => variant.can_clue_rank(self.value),
            _ => false,
        }
    }

    /// Compatibility with the original protocol, where suit 5 was always Rainbow.
    pub fn matches(self, id: Identity) -> bool {
        self.matches_in(Variant::Rainbow, id)
    }

    pub fn matches_in(self, variant: Variant, id: Identity) -> bool {
        if !id.valid(variant) {
            return false;
        }
        let suit = variant.suit_kind(id.suit_index);
        let rules = variant.properties();
        let special = Some(id.rank) == rules.special_rank;
        match self.kind {
            0 if self.value < variant.colour_count() => {
                if suit.whitish() {
                    return false;
                }
                if suit.rainbowish() || (special && rules.special_rank_all_clue_colors) {
                    return true;
                }
                if special && rules.special_rank_no_clue_colors {
                    return false;
                }
                if suit.prism() {
                    return (id.rank - 1) % variant.colour_count() == self.value;
                }
                variant.colour_matches_suit(self.value, id.suit_index)
            }
            1 if (1..=5).contains(&self.value) => {
                if suit.brownish() {
                    return false;
                }
                if special {
                    if rules.special_rank_all_clue_ranks {
                        return id.rank != self.value;
                    }
                    if rules.special_rank_no_clue_ranks {
                        return false;
                    }
                    if rules.special_rank_deceptive {
                        let shift = if id.rank == 1 { 2 } else { 1 };
                        return id.suit_index % 4 + shift == self.value && id.rank != self.value;
                    }
                }
                if suit.pinkish() {
                    return true;
                }
                if rules.chimneys {
                    return id.rank >= self.value;
                }
                if rules.funnels {
                    return id.rank <= self.value;
                }
                id.rank == self.value
            }
            _ => false,
        }
    }

    pub fn possibilities(self, variant: Variant) -> IdentitySet {
        IdentitySet::all(variant)
            .iter()
            .filter(|&id| self.matches_in(variant, id))
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Event {
    Draw {
        player_index: usize,
        order: usize,
        suit_index: i8,
        rank: i8,
    },
    Play {
        player_index: usize,
        order: usize,
        suit_index: u8,
        rank: u8,
    },
    Discard {
        player_index: usize,
        order: usize,
        suit_index: u8,
        rank: u8,
        #[serde(default)]
        failed: bool,
    },
    Clue {
        giver: usize,
        target: usize,
        clue: Clue,
        list: Vec<usize>,
    },
    Turn {
        num: usize,
        current_player_index: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Action {
    #[serde(rename = "type")]
    pub kind: u8,
    pub target: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<u8>,
}

impl Action {
    pub fn play(order: usize) -> Self {
        Self {
            kind: 0,
            target: order,
            value: None,
        }
    }
    pub fn discard(order: usize) -> Self {
        Self {
            kind: 1,
            target: order,
            value: None,
        }
    }
    pub fn clue(target: usize, clue: Clue) -> Self {
        Self {
            kind: 2 + clue.kind,
            target,
            value: Some(clue.value),
        }
    }
    pub fn as_clue(self) -> Option<Clue> {
        if !(2..=3).contains(&self.kind) {
            return None;
        }
        Some(Clue {
            kind: self.kind - 2,
            value: self.value?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClueRecord {
    pub clue: Clue,
    pub giver: usize,
    pub turn: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub order: usize,
    pub owner: usize,
    pub drawn_turn: usize,
    /// Visible to this seat now, or publicly revealed. Own hidden draws stay None.
    pub identity: Option<Identity>,
    /// Literal positive and negative information, shared by every seat.
    pub possible: IdentitySet,
    pub clued: bool,
    pub clues: Vec<ClueRecord>,
}

/// Positive, card-specific clues installed by the upstream puzzle initializer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreClue {
    pub order: usize,
    pub clues: Vec<OpeningHint>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningHint {
    #[serde(flatten)]
    pub clue: Clue,
    pub giver: usize,
}

/// Public board for a puzzle dealt with some cards already spent. Orders in
/// the observation begin at the first hand card, as in upstream test-utils.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Opening {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pre_clues: Vec<PreClue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chop_moved: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub early_game: Option<bool>,
    pub stacks: Vec<u8>,
    pub discards: Vec<[u8; 5]>,
    pub clue_tokens: u8,
    pub strikes: u8,
}

impl Opening {
    pub fn count(&self, id: Identity) -> u8 {
        let suit = usize::from(id.suit_index);
        self.discards[suit][usize::from(id.rank - 1)] + u8::from(self.stacks[suit] >= id.rank)
    }

    fn validate(&self, variant: Variant, initial_deal: usize) -> Result<(), String> {
        if self.stacks.len() != variant.suits() || self.discards.len() != variant.suits()
            || self.clue_tokens > 8 || self.strikes > 2 || self.stacks.iter().any(|&rank| rank > 5)
        {
            return Err("invalid public opening board".into());
        }
        let mut spent = 0;
        for id in IdentitySet::all(variant).iter() {
            let discards = self.discards[usize::from(id.suit_index)][usize::from(id.rank - 1)];
            if discards > variant.copies(id) || self.count(id) > variant.copies(id) {
                return Err("opening exceeds physical copy count".into());
            }
            spent += usize::from(self.count(id));
        }
        if spent + initial_deal > variant.deck_size() {
            return Err("insufficient remaining cards for opening hands".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "WireObservation")]
pub struct Observation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening: Option<Opening>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub starting_seat: usize,
    pub variant: Variant,
    pub level: u8,
    pub player_count: usize,
    pub hand_size: usize,
    pub seat: usize,
    pub events: Vec<Event>,
}

// The compact observation can specify normalized fields directly. A client
// forwarding InitData can instead retain the upstream table options.
#[derive(Deserialize)]
struct WireVariant(#[serde(deserialize_with = "catalog::deserialize")] Variant);

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct TableOptions {
    variant_name: Option<serde_json::Value>,
    one_less_card: bool,
    one_extra_card: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireObservation {
    opening: Option<Opening>,
    #[serde(default)]
    starting_seat: usize,
    variant: Option<WireVariant>,
    level: Option<u8>,
    player_count: Option<usize>,
    player_names: Option<Vec<serde::de::IgnoredAny>>,
    hand_size: Option<usize>,
    seat: Option<usize>,
    our_player_index: Option<usize>,
    events: Vec<Event>,
    #[serde(default)]
    options: TableOptions,
}

fn normal_hand_size(players: usize) -> Result<usize, &'static str> {
    match players {
        2 | 3 => Ok(5),
        4 | 5 => Ok(4),
        6 => Ok(3),
        _ => Err("unsupported player count"),
    }
}

impl TryFrom<WireObservation> for Observation {
    type Error = String;

    fn try_from(raw: WireObservation) -> Result<Self, Self::Error> {
        let options = raw.options;
        let players = raw.player_count.or_else(|| raw.player_names.map(|names| names.len()))
            .ok_or("missing playerCount or playerNames")?;
        let size = normal_hand_size(players)?;
        let variant = match raw.variant {
            Some(WireVariant(variant)) => variant,
            None => catalog::deserialize(options.variant_name.ok_or("missing variant")?)
                .map_err(|error| error.to_string())?,
        };
        Ok(Self {
            opening: raw.opening,
            starting_seat: raw.starting_seat,
            variant,
            level: raw.level.unwrap_or(1),
            player_count: players,
            hand_size: raw.hand_size.unwrap_or_else(|| {
                if options.one_less_card { size - 1 }
                else if options.one_extra_card { size + 1 }
                else { size }
            }),
            seat: raw.seat.or(raw.our_player_index).ok_or("missing seat or ourPlayerIndex")?,
            events: raw.events,
        })
    }
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

impl Observation {
    /// Restore another seat's historical information on a sampled deal. The
    /// returned stream is bounded by the last observed draw. An old draw that
    /// later became public is still hidden at the instant its owner drew it.
    pub fn for_seat(&self, seat: usize, sampled_deck: &[Identity]) -> Result<Self, String> {
        if seat >= self.player_count {
            return Err("invalid observer".into());
        }
        let mut view = self.clone();
        view.seat = seat;
        for event in &mut view.events {
            if let Event::Draw {
                player_index,
                order,
                suit_index,
                rank,
            } = event
            {
                let id = sampled_deck.get(*order).ok_or("missing sampled draw")?;
                if !id.valid(self.variant) {
                    return Err("invalid sampled draw".into());
                }
                if *player_index == seat {
                    (*suit_index, *rank) = (-1, -1);
                } else {
                    (*suit_index, *rank) = (id.suit_index as i8, id.rank as i8);
                }
            }
        }
        Ok(view)
    }
}

#[cfg(test)]
mod tests;

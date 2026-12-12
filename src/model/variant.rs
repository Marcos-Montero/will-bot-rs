use super::{
    descriptor::{Descriptor, Properties},
    Clue, Identity,
};
use serde::{Deserialize, Serialize};

/// Supported Hanabi Live decks. The original protocol calls six-suit Rainbow "rainbow".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Variant {
    #[serde(alias = "No Variant")]
    Base,
    #[serde(alias = "6 Suits")]
    Base6,
    #[serde(alias = "Black (5 Suits)")]
    Black5,
    #[serde(alias = "Black (6 Suits)")]
    Black6,
    #[serde(alias = "White (5 Suits)")]
    White5,
    #[serde(alias = "White (6 Suits)")]
    White6,
    #[serde(alias = "Rainbow (5 Suits)")]
    Rainbow5,
    #[serde(alias = "rainbow6", alias = "Rainbow (6 Suits)")]
    Rainbow,
    #[serde(alias = "Prism (5 Suits)")]
    Prism5,
    #[serde(alias = "Prism (6 Suits)")]
    Prism6,
    #[serde(alias = "Pink (5 Suits)")]
    Pink5,
    #[serde(alias = "Pink (6 Suits)")]
    Pink6,
    #[serde(alias = "Brown (5 Suits)")]
    Brown5,
    #[serde(alias = "Brown (6 Suits)")]
    Brown6,
    #[serde(alias = "Omni (5 Suits)")]
    Omni5,
    #[serde(alias = "Omni (6 Suits)")]
    Omni6,
    #[serde(alias = "Muddy Rainbow (5 Suits)")]
    MuddyRainbow5,
    #[serde(alias = "Muddy Rainbow (6 Suits)")]
    MuddyRainbow6,
    #[serde(alias = "Cocoa Rainbow (5 Suits)")]
    CocoaRainbow5,
    #[serde(alias = "Cocoa Rainbow (6 Suits)")]
    CocoaRainbow6,
    #[serde(alias = "Dark Rainbow (5 Suits)")]
    DarkRainbow5,
    #[serde(alias = "Dark Rainbow (6 Suits)")]
    DarkRainbow6,
    #[serde(alias = "Pink-Ones (5 Suits)")]
    PinkOnes5,
    #[serde(alias = "Pink-Ones (6 Suits)")]
    PinkOnes6,
    #[serde(alias = "Deceptive-Ones (5 Suits)")]
    DeceptiveOnes5,
    #[serde(alias = "Deceptive-Ones (6 Suits)")]
    DeceptiveOnes6,
    #[serde(untagged)]
    Custom(Descriptor),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SuitKind {
    #[default]
    Standard,
    Black,
    White,
    Rainbow,
    Prism,
    Pink,
    Brown,
    Omni,
    MuddyRainbow,
    CocoaRainbow,
    DarkRainbow,
    DarkPink,
    DarkBrown,
    DarkPrism,
    DarkOmni,
    DarkNull,
    Gray,
    GrayPink,
    LightPink,
    Null,
    Other(u8),
}

const WHITISH: u8 = 1;
const RAINBOWISH: u8 = 2;
const BROWNISH: u8 = 4;
const PINKISH: u8 = 8;
const DARK: u8 = 16;
const PRISM: u8 = 32;

impl SuitKind {
    pub(super) fn from_name(name: &str) -> Self {
        match name {
            "Black" => Self::Black,
            "White" => Self::White,
            "Rainbow" => Self::Rainbow,
            "Prism" => Self::Prism,
            "Pink" => Self::Pink,
            "Brown" => Self::Brown,
            "Omni" => Self::Omni,
            "Muddy Rainbow" => Self::MuddyRainbow,
            "Cocoa Rainbow" => Self::CocoaRainbow,
            "Dark Rainbow" => Self::DarkRainbow,
            "Dark Pink" => Self::DarkPink,
            "Dark Brown" => Self::DarkBrown,
            "Dark Prism" => Self::DarkPrism,
            "Dark Omni" => Self::DarkOmni,
            "Dark Null" => Self::DarkNull,
            "Gray" => Self::Gray,
            "Gray Pink" => Self::GrayPink,
            "Light Pink" => Self::LightPink,
            "Null" => Self::Null,
            _ => {
                let mut bits = 0;
                for (test, needles) in [
                    (WHITISH, &["White", "Gray", "Light", "Null"][..]),
                    (RAINBOWISH, &["Rainbow", "Omni"]),
                    (BROWNISH, &["Brown", "Muddy", "Cocoa", "Null"]),
                    (PINKISH, &["Pink", "Omni"]),
                    (DARK, &["Black", "Dark", "Gray", "Cocoa"]),
                    (PRISM, &["Prism"]),
                ] {
                    if needles.iter().any(|needle| name.contains(needle)) {
                        bits |= test;
                    }
                }
                if bits == 0 {
                    Self::Standard
                } else {
                    Self::Other(bits)
                }
            }
        }
    }

    fn flags(self) -> u8 {
        match self {
            Self::Standard => 0,
            Self::Black => DARK,
            Self::White => WHITISH,
            Self::Rainbow => RAINBOWISH,
            Self::Prism => PRISM,
            Self::Pink => PINKISH,
            Self::Brown => BROWNISH,
            Self::Omni => RAINBOWISH | PINKISH,
            Self::MuddyRainbow => BROWNISH | RAINBOWISH,
            Self::CocoaRainbow => BROWNISH | RAINBOWISH | DARK,
            Self::DarkRainbow => DARK | RAINBOWISH,
            Self::DarkPink => DARK | PINKISH,
            Self::DarkBrown => DARK | BROWNISH,
            Self::DarkPrism => DARK | PRISM,
            Self::DarkOmni => DARK | RAINBOWISH | PINKISH,
            Self::DarkNull => DARK | WHITISH | BROWNISH,
            Self::Gray => DARK | WHITISH,
            Self::GrayPink => DARK | WHITISH | PINKISH,
            Self::LightPink => WHITISH | PINKISH,
            Self::Null => WHITISH | BROWNISH,
            Self::Other(bits) => bits,
        }
    }

    pub fn whitish(self) -> bool {
        self.flags() & WHITISH != 0
    }
    pub fn rainbowish(self) -> bool {
        self.flags() & RAINBOWISH != 0
    }
    pub fn brownish(self) -> bool {
        self.flags() & BROWNISH != 0
    }
    pub fn pinkish(self) -> bool {
        self.flags() & PINKISH != 0
    }
    pub fn dark(self) -> bool {
        self.flags() & DARK != 0
    }
    pub fn prism(self) -> bool {
        self.flags() & PRISM != 0
    }
    fn has_colour_clue(self) -> bool {
        self.flags() & (WHITISH | RAINBOWISH | PRISM) == 0
    }
}

impl Variant {
    /// Every special suit occupies the last slot in the upstream catalog.
    fn layout(self) -> (u8, SuitKind) {
        use SuitKind::*;
        match self {
            Self::Base | Self::PinkOnes5 | Self::DeceptiveOnes5 => (5, Standard),
            Self::Base6 | Self::PinkOnes6 | Self::DeceptiveOnes6 => (6, Standard),
            Self::Black5 => (5, Black),
            Self::Black6 => (6, Black),
            Self::White5 => (5, White),
            Self::White6 => (6, White),
            Self::Rainbow5 => (5, Rainbow),
            Self::Rainbow => (6, Rainbow),
            Self::Prism5 => (5, Prism),
            Self::Prism6 => (6, Prism),
            Self::Pink5 => (5, Pink),
            Self::Pink6 => (6, Pink),
            Self::Brown5 => (5, Brown),
            Self::Brown6 => (6, Brown),
            Self::Omni5 => (5, Omni),
            Self::Omni6 => (6, Omni),
            Self::MuddyRainbow5 => (5, MuddyRainbow),
            Self::MuddyRainbow6 => (6, MuddyRainbow),
            Self::CocoaRainbow5 => (5, CocoaRainbow),
            Self::CocoaRainbow6 => (6, CocoaRainbow),
            Self::DarkRainbow5 => (5, DarkRainbow),
            Self::DarkRainbow6 => (6, DarkRainbow),
            Self::Custom(desc) => (desc.count, desc.suits[usize::from(desc.count - 1)].kind()),
        }
    }

    pub(crate) fn has_log_collisions(self) -> bool {
        matches!(self, Self::Custom(d) if (0..d.count).any(|i| d.log_suits[usize::from(i)] != i))
    }

    /// Index for JS maps keyed by logCard. Physical identities remain distinct
    /// when Will assigns two suits the same abbreviation.
    pub fn log_index(self, id: Identity) -> usize {
        let suit = match self {
            Self::Custom(descriptor) => descriptor.log_suits[usize::from(id.suit_index)],
            _ => id.suit_index,
        };
        usize::from(suit) * 5 + usize::from(id.rank - 1)
    }

    pub fn suits(self) -> usize {
        usize::from(self.layout().0)
    }

    pub fn special_suit(self) -> Option<(u8, SuitKind)> {
        if let Self::Custom(desc) = self {
            return desc.suits[..usize::from(desc.count)]
                .iter()
                .enumerate()
                .find(|(_, suit)| suit.kind() != SuitKind::Standard)
                .map(|(index, suit)| (index as u8, suit.kind()));
        }
        let (size, last) = self.layout();
        (last != SuitKind::Standard).then_some((size - 1, last))
    }

    pub fn find_suit(self, predicate: fn(SuitKind) -> bool) -> Option<u8> {
        (0..self.suits() as u8).find(|&index| predicate(self.suit_kind(index)))
    }

    pub fn suit_kind(self, index: u8) -> SuitKind {
        if let Self::Custom(desc) = self {
            return desc
                .suits
                .get(usize::from(index))
                .map_or(SuitKind::Standard, |s| s.kind());
        }
        let (size, last) = self.layout();
        if index == size - 1 {
            last
        } else {
            SuitKind::Standard
        }
    }

    fn named_suit(self, index: u8) -> Option<&'static str> {
        if usize::from(index) >= self.suits() {
            return None;
        }
        Some(match self.suit_kind(index) {
            SuitKind::Standard => {
                ["Red", "Yellow", "Green", "Blue", "Purple", "Teal"][usize::from(index)]
            }
            SuitKind::Black => "Black",
            SuitKind::White => "White",
            SuitKind::Rainbow => "Rainbow",
            SuitKind::Prism => "Prism",
            SuitKind::Pink => "Pink",
            SuitKind::Brown => "Brown",
            SuitKind::Omni => "Omni",
            SuitKind::MuddyRainbow => "Muddy Rainbow",
            SuitKind::CocoaRainbow => "Cocoa Rainbow",
            SuitKind::DarkRainbow => "Dark Rainbow",
            _ => return None,
        })
    }

    pub fn suit_has(self, index: u8, fragment: &str) -> bool {
        match self {
            Self::Custom(desc) => desc
                .suits
                .get(usize::from(index))
                .is_some_and(|s| index < desc.count && s.has(fragment)),
            _ => self
                .named_suit(index)
                .is_some_and(|name| name.contains(fragment)),
        }
    }

    pub fn suit_is(self, index: u8, needle: &str) -> bool {
        match self {
            Self::Custom(desc) => desc
                .suits
                .get(usize::from(index))
                .is_some_and(|s| index < desc.count && s.is(needle)),
            _ => self.named_suit(index) == Some(needle),
        }
    }

    pub fn colour_count(self) -> u8 {
        if let Self::Custom(desc) = self {
            return desc.suits[..usize::from(desc.count)]
                .iter()
                .filter(|s| s.kind().has_colour_clue())
                .count() as u8;
        }
        let (size, last) = self.layout();
        size - u8::from(!last.has_colour_clue())
    }

    pub fn colour_suit_index(self, colour: u8) -> Option<u8> {
        if let Self::Custom(desc) = self {
            return (0..desc.count)
                .filter(|&i| desc.suits[usize::from(i)].kind().has_colour_clue())
                .nth(usize::from(colour));
        }
        (colour < self.colour_count()).then_some(colour)
    }

    pub(super) fn colour_matches_suit(self, colour: u8, suit: u8) -> bool {
        if let Self::Custom(desc) = self {
            return self.colour_suit_index(colour).is_some_and(|slot| {
                desc.suits[usize::from(slot)] == desc.suits[usize::from(suit)]
            });
        }
        colour == suit
    }

    pub(super) fn properties(self) -> Properties {
        match self {
            Self::Custom(desc) => desc.properties,
            Self::PinkOnes5 | Self::PinkOnes6 => Properties {
                special_rank: Some(1),
                special_rank_all_clue_ranks: true,
                ..Properties::default()
            },
            Self::DeceptiveOnes5 | Self::DeceptiveOnes6 => Properties {
                special_rank: Some(1),
                special_rank_deceptive: true,
                ..Properties::default()
            },
            _ => Properties::default(),
        }
    }

    pub fn critical_rank(self) -> Option<u8> {
        self.properties().critical_rank
    }

    pub fn can_clue_rank(self, rank: u8) -> bool {
        let p = self.properties();
        (1..=5).contains(&rank)
            && !(Some(rank) == p.special_rank
                && (p.special_rank_all_clue_ranks
                    || p.special_rank_no_clue_ranks
                    || p.special_rank_deceptive))
    }

    pub fn rank_clues(self) -> impl Iterator<Item = u8> {
        (1..=5).filter(move |&rank| self.can_clue_rank(rank))
    }

    /// Same enumeration order and special-rank exclusion as upstream State.allValidClues.
    pub fn clues(self) -> impl Iterator<Item = Clue> {
        self.rank_clues()
            .map(|value| Clue { kind: 1, value })
            .chain((0..self.colour_count()).map(|value| Clue { kind: 0, value }))
    }

    /// Upstream direct_clues checks clueRanks, independently of State.allValidClues.
    pub fn direct_clues(self, id: Identity) -> impl Iterator<Item = Clue> {
        let mask = match self {
            Self::Custom(desc) => desc.clue_ranks.unwrap_or(31),
            Self::PinkOnes5 | Self::PinkOnes6 | Self::DeceptiveOnes5 | Self::DeceptiveOnes6 => 30,
            _ => 31,
        };
        (0..self.colour_count())
            .map(|value| Clue { kind: 0, value })
            .chain(
                (1..=5)
                    .filter(move |rank| mask & (1 << (rank - 1)) != 0)
                    .map(|value| Clue { kind: 1, value }),
            )
            .filter(move |&clue| clue.matches_in(self, id))
    }

    pub fn copies(self, id: Identity) -> u8 {
        if !id.valid(self) {
            return 0;
        }
        if self.suit_kind(id.suit_index).dark() || Some(id.rank) == self.critical_rank() {
            1
        } else {
            id.copies()
        }
    }

    pub fn deck_size(self) -> usize {
        if matches!(self, Self::Custom(_)) {
            return super::IdentitySet::all(self)
                .iter()
                .map(|id| usize::from(self.copies(id)))
                .sum();
        }
        let (size, last) = self.layout();
        usize::from(size) * 10 - if last.dark() { 5 } else { 0 }
    }
}

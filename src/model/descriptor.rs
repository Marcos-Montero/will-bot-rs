use super::variant::SuitKind;
use serde::{Deserialize, Serialize};

// Names present in the pinned Hanabi Live catalog. Indexing the spellings keeps
// Variant copyable even when an observation supplies its own suit order.
const NAMES: &[&str] = &[
    "Aqua EA",
    "Beatnik",
    "Berry",
    "Berry EA",
    "Black",
    "Black Reversed",
    "Blue",
    "Blue Reversed",
    "Brown",
    "Cardinal",
    "Carrot",
    "Cobalt",
    "Cocoa Rainbow",
    "Cyan",
    "Dark Brown",
    "Dark Null",
    "Dark Omni",
    "Dark Orange",
    "Dark Orange Reversed",
    "Dark Pink",
    "Dark Prism",
    "Dark Prism Reversed",
    "Dark Rainbow",
    "Dark Rainbow Reversed",
    "Emerald",
    "Geas",
    "Gold",
    "Gray",
    "Gray Pink",
    "Gray Reversed",
    "Green",
    "Ice EA",
    "Indigo",
    "Jade",
    "Jungle",
    "Light Pink",
    "Lime",
    "Magenta",
    "Mahogany",
    "Maroon",
    "Muddy Rainbow",
    "Navy",
    "Navy EA",
    "Null",
    "Ocean EA",
    "Olive",
    "Omni",
    "Orange",
    "Orange Reversed",
    "Peach",
    "Pink",
    "Plum",
    "Prism",
    "Prism Reversed",
    "Purple",
    "Purple Reversed",
    "Rainbow",
    "Rainbow Reversed",
    "Red",
    "Ruby",
    "Sky",
    "Sky EA",
    "Tan",
    "Tangerine",
    "Taupe",
    "Teal",
    "Teal Reversed",
    "Tomato",
    "Violet",
    "White",
    "White Reversed",
    "Yam",
    "Yellow",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Properties {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub special_rank: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub critical_rank: Option<u8>,
    #[serde(skip_serializing_if = "is_false")]
    pub special_rank_all_clue_colors: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub special_rank_all_clue_ranks: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub special_rank_no_clue_colors: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub special_rank_no_clue_ranks: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub special_rank_deceptive: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub chimneys: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub funnels: bool,
}

fn is_false(value: &bool) -> bool {
    !value
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct JsonDescriptor {
    suits: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    clue_ranks: Option<Vec<u8>>,
    #[serde(flatten)]
    properties: Properties,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Suit {
    // Official catalog ID, or NAMES.len() + the first slot using a custom name.
    name: u8,
    kind: SuitKind,
}

impl Suit {
    fn new(name: &str, first_slot: usize) -> Self {
        Self {
            name: NAMES
                .binary_search(&name)
                .unwrap_or(NAMES.len() + first_slot) as u8,
            kind: SuitKind::from_name(name),
        }
    }

    pub(super) fn kind(self) -> SuitKind {
        self.kind
    }

    fn spelling(self) -> String {
        if let Some(name) = NAMES.get(usize::from(self.name)) {
            return (*name).to_owned();
        }
        // Unlisted names have no semantics in upstream beyond name equality
        // and the suit regexes. Preserve both when reserializing the descriptor.
        let mut name = format!("Custom{}", usize::from(self.name) - NAMES.len());
        for (flag, tag) in [
            (self.kind.whitish(), " White"),
            (self.kind.rainbowish(), " Rainbow"),
            (self.kind.brownish(), " Brown"),
            (self.kind.pinkish(), " Pink"),
            (self.kind.dark(), " Dark"),
            (self.kind.prism(), " Prism"),
        ] {
            if flag {
                name.push_str(tag);
            }
        }
        name
    }

    pub(super) fn has(self, fragment: &str) -> bool {
        NAMES
            .get(usize::from(self.name))
            .is_some_and(|name| name.contains(fragment))
    }

    pub(super) fn is(self, needle: &str) -> bool {
        NAMES
            .get(usize::from(self.name))
            .is_some_and(|&name| name == needle)
    }
}

/// Physical rules from an upstream JSONVariant object. Cosmetic fields are
/// omitted when serializing. All catalog suit spellings round-trip unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "JsonDescriptor", into = "JsonDescriptor")]
pub struct Descriptor {
    pub(super) count: u8,
    pub(super) suits: [Suit; 6],
    pub(super) properties: Properties,
    pub(super) clue_ranks: Option<u8>,
}

impl TryFrom<JsonDescriptor> for Descriptor {
    type Error = String;

    fn try_from(raw: JsonDescriptor) -> Result<Self, String> {
        if !(3..=6).contains(&raw.suits.len()) {
            return Err("variant requires 3 to 6 suits".into());
        }
        if raw
            .properties
            .special_rank
            .into_iter()
            .chain(raw.properties.critical_rank)
            .any(|rank| !(1..=5).contains(&rank))
        {
            return Err("variant rank outside 1–5".into());
        }
        let mut suits = [Suit::default(); 6];
        for (slot, name) in raw.suits.iter().enumerate() {
            if name.is_empty() {
                return Err("empty suit name".into());
            }
            let first = raw.suits[..slot]
                .iter()
                .position(|s| s == name)
                .unwrap_or(slot);
            suits[slot] = Suit::new(name, first);
        }
        let clue_ranks = raw
            .clue_ranks
            .map(|ranks| {
                ranks.into_iter().try_fold(0u8, |mask, rank| {
                    if (1..=5).contains(&rank) {
                        Ok(mask | 1 << (rank - 1))
                    } else {
                        Err("invalid clue rank".to_string())
                    }
                })
            })
            .transpose()?;
        Ok(Self {
            count: raw.suits.len() as u8,
            suits,
            properties: raw.properties,
            clue_ranks,
        })
    }
}

impl From<Descriptor> for JsonDescriptor {
    fn from(desc: Descriptor) -> Self {
        Self {
            suits: desc.suits[..usize::from(desc.count)]
                .iter()
                .map(|suit| suit.spelling())
                .collect(),
            clue_ranks: desc.clue_ranks.map(|mask| {
                (1..=5)
                    .filter(|rank| mask & (1 << (rank - 1)) != 0)
                    .collect()
            }),
            properties: desc.properties,
        }
    }
}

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
    short_forms: Option<Vec<Option<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    clue_ranks: Option<Vec<u8>>,
    #[serde(flatten)]
    properties: Properties,
}

// These literals are the upstream physical regexes and the more specific
// substrings H-Group uses for special saves. Record each match independently
// so "Dark ... Pink" cannot become the contiguous "Dark Pink" during replay.
const SUIT_TERMS: &[&str] = &[
    "White", "Gray", "Light", "Null", "Rainbow", "Omni", "Brown", "Muddy",
    "Cocoa", "Pink", "Black", "Dark", "Prism", "Dark Rainbow", "Dark Prism",
    "Dark Brown", "Dark Pink",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Suit {
    // Official catalog ID, or NAMES.len() + the first slot using a custom name.
    name: u8,
    kind: SuitKind,
    custom_terms: u32,
}

impl Suit {
    fn new(name: &str, first_slot: usize) -> Self {
        let catalog_id = NAMES.binary_search(&name).ok();
        let custom_terms = if catalog_id.is_some() {
            0
        } else {
            SUIT_TERMS.iter().enumerate().fold(0, |mask, (i, term)| {
                mask | (u32::from(name.contains(term)) << i)
            })
        };
        Self {
            name: catalog_id.unwrap_or(NAMES.len() + first_slot) as u8,
            kind: SuitKind::from_name(name),
            custom_terms,
        }
    }

    pub(super) fn kind(self) -> SuitKind {
        self.kind
    }

    fn spelling(self) -> String {
        if let Some(name) = NAMES.get(usize::from(self.name)) {
            return (*name).to_owned();
        }
        let mut name = format!("Custom{}", usize::from(self.name) - NAMES.len());
        for (i, term) in SUIT_TERMS.iter().enumerate() {
            if self.custom_terms & (1 << i) != 0 {
                name.push('|');
                name.push_str(term);
            }
        }
        name
    }

    pub(super) fn has(self, fragment: &str) -> bool {
        if let Some(name) = NAMES.get(usize::from(self.name)) {
            return name.contains(fragment);
        }
        SUIT_TERMS.iter().position(|&term| term == fragment)
            .is_some_and(|i| self.custom_terms & (1 << i) != 0)
    }

    pub(super) fn is(self, needle: &str) -> bool {
        NAMES
            .get(usize::from(self.name))
            .is_some_and(|&name| name == needle)
    }
}

// getShortForms falls back to the first unused character after consulting
// suits.json. Will always assigns its three explicit overrides, even when an
// earlier suit already uses that abbreviation.
fn default_short_forms(suits: &[String]) -> Vec<Option<String>> {
    let mut forms = Vec::with_capacity(suits.len());
    for name in suits {
        let lower = name.to_lowercase();
        let abbreviation = match name.as_str() {
            "Black" => "k",
            "Pink" | "Dark Pink" | "Gray Pink" | "Light Pink" | "Prism" | "Dark Prism" => "i",
            "Brown" | "Dark Brown" => "n",
            "Rainbow" | "Dark Rainbow" | "Cocoa Rainbow" => "m",
            "Null" | "Dark Null" => "u",
            "Gray" => "a",
            "Dark Omni" | "Dark Orange" => "o",
            _ => &lower[..lower.chars().next().map_or(0, char::len_utf8)],
        };
        let mut value = Some(abbreviation.to_owned());
        if !matches!(name.as_str(), "Black" | "Pink" | "Brown") && forms.contains(&value) {
            value = lower.chars().map(|c| c.to_string()).find(|c|
                !forms.iter().any(|used| used.as_ref() == Some(c)));
        }
        forms.push(value);
    }
    forms
}

fn suit_keys(forms: &[Option<String>], count: usize) -> [u8; 6] {
    let mut keys = [0; 6];
    for (i,key) in keys.iter_mut().enumerate().take(count) {
        let form = forms.get(i).and_then(Option::as_ref);
        *key = (0..i).find(|&j| forms.get(j).and_then(Option::as_ref) == form).unwrap_or(i) as u8;
    }
    keys
}

/// Physical rules from an upstream JSONVariant object. Cosmetic fields are
/// omitted when serializing. All catalog suit spellings round-trip unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "JsonDescriptor", into = "JsonDescriptor")]
pub struct Descriptor {
    pub(super) count: u8,
    pub(super) suits: [Suit; 6],
    pub(super) log_suits: [u8; 6],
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
        let forms = raw.short_forms.unwrap_or_else(|| default_short_forms(&raw.suits));
        Ok(Self {
            count: raw.suits.len() as u8,
            log_suits: suit_keys(&forms, raw.suits.len()),
            suits,
            properties: raw.properties,
            clue_ranks,
        })
    }
}

impl From<Descriptor> for JsonDescriptor {
    fn from(desc: Descriptor) -> Self {
        let count = usize::from(desc.count);
        let suits: Vec<_> = desc.suits[..count].iter().map(|suit| suit.spelling()).collect();
        let default_keys = suit_keys(&default_short_forms(&suits), count);
        let short_forms = (default_keys != desc.log_suits).then(||
            desc.log_suits[..count].iter().map(|i| Some(char::from(b'a' + *i).to_string())).collect()
        );
        Self {
            suits,
            short_forms,
            clue_ranks: desc.clue_ranks.map(|mask| {
                (1..=5)
                    .filter(|rank| mask & (1 << (rank - 1)) != 0)
                    .collect()
            }),
            properties: desc.properties,
        }
    }
}

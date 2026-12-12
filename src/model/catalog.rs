//! Name and numeric ID lookup in the catalog used by Will-Bot's getVariant.
use super::{Descriptor, Variant};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

#[derive(Deserialize)]
struct Source {
    profiles: Vec<Descriptor>,
    names: Vec<(String, u32, usize)>,
}

struct Catalog {
    by_name: HashMap<String, Variant>,
    by_id: HashMap<u32, Variant>,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let source: Source = serde_json::from_str(include_str!("../../catalog/variants.json"))
        .expect("generated Hanabi Live variant registry");
    let mut by_name = HashMap::with_capacity(source.names.len());
    let mut by_id = HashMap::with_capacity(source.names.len());
    for (name, id, index) in source.names {
        let variant = Variant::Custom(source.profiles[index]);
        by_id.insert(id, variant);
        by_name.insert(name, variant);
    }
    Catalog { by_name, by_id }
});

pub(super) fn deserialize<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Variant, D::Error> {
    use serde::de::Error;
    let value = serde_json::Value::deserialize(input)?;
    match value {
        serde_json::Value::String(name) => {
            // Existing Finesse save keys and the common named profiles avoid loading the registry.
            let known = serde::de::value::StrDeserializer::<serde::de::value::Error>::new(&name);
            Variant::deserialize(known).ok().or_else(|| CATALOG.by_name.get(&name).copied())
                .ok_or_else(|| D::Error::custom(format!("unknown Will-Bot variant: {name}")))
        }
        serde_json::Value::Number(n) => n.as_u64().and_then(|v| u32::try_from(v).ok())
            .and_then(|id| CATALOG.by_id.get(&id).copied())
            .ok_or_else(|| D::Error::custom(format!("unknown Will-Bot variant id: {n}"))),
        descriptor => serde_json::from_value(descriptor).map_err(D::Error::custom),
    }
}

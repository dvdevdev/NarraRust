use std::{collections::HashMap, sync::LazyLock};

static PT: LazyLock<HashMap<String, String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../strings/pt.json")).unwrap_or_default());
static EN: LazyLock<HashMap<String, String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../strings/en.json")).unwrap_or_default());
static ES: LazyLock<HashMap<String, String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../strings/es.json")).unwrap_or_default());

pub fn lookup(language: &str, key: &str) -> Option<String> {
    let map = match language {
        "pt" => &*PT,
        "es" => &*ES,
        _ => &*EN,
    };
    map.get(key).cloned().or_else(|| {
        let (prefix, suffix) = key.split_once(": ")?;
        map.get(prefix)
            .map(|translated| format!("{translated}: {suffix}"))
    })
}

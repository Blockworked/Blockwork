//! Translations keyed by the same context, source and disambiguation as Qt.

use std::{collections::HashMap, sync::LazyLock};

type Messages = HashMap<String, HashMap<String, Vec<String>>>;
type Contexts = HashMap<String, Messages>;

static CATALOGS: LazyLock<HashMap<String, Contexts>> = LazyLock::new(|| {
    serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/translations.json")))
        .expect("compiled translation catalogs")
});

/// Look up a single translation. Missing and empty messages use the source.
pub fn translate<'a>(locale: &str, context: &str, source: &'a str) -> &'a str {
    forms(locale, context, source, "")
        .filter(|forms| forms.len() == 1)
        .map_or(source, |forms| forms[0].as_str())
}

/// Every language with a catalog, by code, sorted.
pub fn languages() -> Vec<&'static str> {
    let mut codes: Vec<_> = CATALOGS.keys().map(String::as_str).collect();
    codes.sort_unstable();
    codes
}

/// Look up the forms in Qt's catalog order for the requested locale.
pub fn forms(
    locale: &str,
    context: &str,
    source: &str,
    disambiguation: &str,
) -> Option<&'static [String]> {
    let locale = locale.split(['.', '@']).next()?.replace('-', "_");
    let find = |locale| {
        CATALOGS
            .get(locale)?
            .get(context)?
            .get(source)?
            .get(disambiguation)
            .map(Vec::as_slice)
    };
    find(locale.as_str()).or_else(|| find(locale.split_once('_')?.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_up_qt_context_and_falls_back_to_source() {
        assert_eq!(CATALOGS.len(), 31);
        assert_eq!(
            translate("de-DE.UTF-8", "SettingsPage", "Animation speed"),
            "Animationsgeschwindigkeit"
        );
        assert_eq!(translate("de", "missing context", "Start"), "Start");
        assert_eq!(translate("unknown", "BlockCatalog", "Start"), "Start");
    }
}

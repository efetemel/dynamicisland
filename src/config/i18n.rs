use std::collections::HashMap;
use std::path::Path;

const EMBEDDED_TR: &str = include_str!("../../locales/tr.json");
const EMBEDDED_EN: &str = include_str!("../../locales/en.json");

#[derive(Debug, Clone)]
pub struct I18n {
    lang: String,
    strings: HashMap<String, String>,
    fallback: HashMap<String, String>,
}

impl I18n {
    pub fn load(lang: &str) -> Self {
        let fallback: HashMap<String, String> =
            serde_json::from_str(EMBEDDED_EN).unwrap_or_default();

        // Try external locales/<lang>.json next to executable or workspace first
        let mut strings = Self::try_load_file(lang);

        if strings.is_none() {
            let embedded = match lang {
                "tr" => EMBEDDED_TR,
                _ => EMBEDDED_EN,
            };
            strings = serde_json::from_str(embedded).ok();
        }

        Self {
            lang: lang.to_string(),
            strings: strings.unwrap_or_else(|| fallback.clone()),
            fallback,
        }
    }

    fn try_load_file(lang: &str) -> Option<HashMap<String, String>> {
        let filename = format!("{lang}.json");
        let candidates = [
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("locales").join(&filename))),
            Some(Path::new("locales").join(&filename)),
        ];
        for path in candidates.into_iter().flatten() {
            if let Ok(content) = std::fs::read_to_string(&path) {
                if let Ok(map) = serde_json::from_str::<HashMap<String, String>>(&content) {
                    return Some(map);
                }
            }
        }
        None
    }

    pub fn lang(&self) -> &str {
        &self.lang
    }

    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.strings
            .get(key)
            .or_else(|| self.fallback.get(key))
            .map(|s| s.as_str())
            .unwrap_or(key)
    }

    pub fn list_split<'a>(&'a self, key: &'a str) -> Vec<&'a str> {
        self.t(key).split(',').map(|s| s.trim()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tr_and_en_have_matching_keys() {
        let tr: HashMap<String, String> = serde_json::from_str(EMBEDDED_TR).unwrap();
        let en: HashMap<String, String> = serde_json::from_str(EMBEDDED_EN).unwrap();
        for key in en.keys() {
            assert!(tr.contains_key(key), "Missing key in tr.json: {key}");
        }
        for key in tr.keys() {
            assert!(en.contains_key(key), "Missing key in en.json: {key}");
        }
    }
}

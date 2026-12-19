use crate::providers::clipboard::{write_clipboard_text, ClipboardHandle};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct TranslateSnapshot {
    pub direction: String, // "to_tr" | "to_en"
    pub source_text: String,
    pub translated_text: String,
    pub detected_lang: String,
    pub loading: bool,
    pub copied_flash: bool,
    pub error: String,
}

impl Default for TranslateSnapshot {
    fn default() -> Self {
        Self {
            direction: "to_tr".to_string(),
            source_text: String::new(),
            translated_text: String::new(),
            detected_lang: String::new(),
            loading: false,
            copied_flash: false,
            error: String::new(),
        }
    }
}

#[derive(Clone)]
pub struct TranslateHandle {
    state: Arc<Mutex<TranslateSnapshot>>,
    wake: Arc<(Mutex<bool>, Condvar)>,
    visible: Arc<AtomicBool>,
}

impl TranslateHandle {
    pub fn start(
        clipboard: ClipboardHandle,
        notify_redraw: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Self {
        let state = Arc::new(Mutex::new(TranslateSnapshot::default()));
        let wake = Arc::new((Mutex::new(false), Condvar::new()));
        let visible = Arc::new(AtomicBool::new(false));

        let state_bg = state.clone();
        let wake_bg = wake.clone();
        let vis_bg = visible.clone();

        std::thread::Builder::new()
            .name("translate-worker".into())
            .spawn(move || {
                let agent = ureq::AgentBuilder::new()
                    .timeout_connect(Duration::from_secs(5))
                    .timeout_read(Duration::from_secs(8))
                    .user_agent("Mozilla/5.0")
                    .build();

                let mut last_key = String::new();

                loop {
                    if !vis_bg.load(Ordering::Relaxed) {
                        let (lock, cvar) = &*wake_bg;
                        let mut triggered = lock.lock().unwrap_or_else(|e| e.into_inner());
                        while !*triggered && !vis_bg.load(Ordering::Relaxed) {
                            triggered = cvar.wait(triggered).unwrap_or_else(|e| e.into_inner());
                        }
                        *triggered = false;
                        if !vis_bg.load(Ordering::Relaxed) {
                            continue;
                        }
                    }

                    let clip_latest = clipboard
                        .snapshot()
                        .items
                        .first()
                        .map(|e| e.text.trim().to_string())
                        .unwrap_or_default();

                    let (dir, should_skip) = {
                        let s = state_bg.lock().unwrap_or_else(|e| e.into_inner());
                        let skip = clip_latest.is_empty()
                            || clip_latest.len() > 600
                            || clip_latest == s.translated_text
                            || clip_latest.starts_with("http://")
                            || clip_latest.starts_with("https://");
                        (s.direction.clone(), skip)
                    };

                    let key = format!("{}|{}", dir, clip_latest);
                    if !should_skip && key != last_key {
                        last_key = key;
                        {
                            let mut s = state_bg.lock().unwrap_or_else(|e| e.into_inner());
                            s.source_text = clip_latest.clone();
                            s.loading = true;
                            s.copied_flash = false;
                            s.error.clear();
                        }
                        if let Some(ref cb) = notify_redraw {
                            cb();
                        }

                        let target_lang = if dir == "to_en" { "en" } else { "tr" };
                        let res = fetch_translation(&agent, &clip_latest, target_lang);
                        {
                            let mut s = state_bg.lock().unwrap_or_else(|e| e.into_inner());
                            s.loading = false;
                            match res {
                                Ok((translated, detected)) => {
                                    s.translated_text = translated;
                                    s.detected_lang = detected;
                                    s.error.clear();
                                }
                                Err(e) => {
                                    s.error = e;
                                }
                            }
                        }
                        if let Some(ref cb) = notify_redraw {
                            cb();
                        }
                    }

                    let (lock, cvar) = &*wake_bg;
                    let mut triggered = lock.lock().unwrap_or_else(|e| e.into_inner());
                    if !*triggered {
                        let (guard, _) = cvar
                            .wait_timeout(triggered, Duration::from_millis(900))
                            .unwrap_or_else(|e| e.into_inner());
                        triggered = guard;
                    }
                    *triggered = false;
                }
            })
            .ok();

        Self {
            state,
            wake,
            visible,
        }
    }

    pub fn set_visible(&self, vis: bool) {
        let prev = self.visible.swap(vis, Ordering::Relaxed);
        if vis && !prev {
            self.notify_wake();
        }
    }

    #[cfg(test)]
    pub fn mock() -> Self {
        Self {
            state: Arc::new(Mutex::new(TranslateSnapshot {
                direction: "to_tr".into(),
                source_text: "Hello world".into(),
                translated_text: "Merhaba dünya".into(),
                detected_lang: "EN".into(),
                loading: false,
                copied_flash: false,
                error: String::new(),
            })),
            wake: Arc::new((Mutex::new(false), Condvar::new())),
            visible: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn snapshot(&self) -> TranslateSnapshot {
        self.state.lock().unwrap().clone()
    }

    pub fn toggle_direction(&self) {
        {
            let mut s = self.state.lock().unwrap();
            s.direction = if s.direction == "to_tr" {
                "to_en".to_string()
            } else {
                "to_tr".to_string()
            };
            s.copied_flash = false;
        }
        self.notify_wake();
    }

    pub fn copy_translation(&self) {
        let text = {
            let mut s = self.state.lock().unwrap();
            if s.translated_text.is_empty() {
                None
            } else {
                s.copied_flash = true;
                Some(s.translated_text.clone())
            }
        };
        if let Some(t) = text {
            write_clipboard_text(&t);
        }
    }

    fn notify_wake(&self) {
        let (lock, cvar) = &*self.wake;
        let mut t = lock.lock().unwrap();
        *t = true;
        cvar.notify_one();
    }
}

fn fetch_translation(
    agent: &ureq::Agent,
    text: &str,
    target_lang: &str,
) -> Result<(String, String), String> {
    let encoded = url_encode(text);
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={}&dt=t&q={}",
        target_lang, encoded
    );
    let resp = agent
        .get(&url)
        .call()
        .map_err(|_| "Çeviri sunucusuna ulaşılamadı".to_string())?;
    let json: Value = resp
        .into_json()
        .map_err(|_| "Çeviri yanıtı okunamadı".to_string())?;
    parse_google_translate_response(&json)
}

pub fn parse_google_translate_response(json: &Value) -> Result<(String, String), String> {
    let sentences = json
        .get(0)
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Geçersiz çeviri verisi".to_string())?;

    let mut out = String::new();
    for seg in sentences {
        if let Some(part) = seg.get(0).and_then(|v| v.as_str()) {
            out.push_str(part);
        }
    }
    let detected = json
        .get(2)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_uppercase();

    let trimmed = out.trim().to_string();
    if trimmed.is_empty() {
        return Err("Çeviri boş döndü".to_string());
    }
    Ok((trimmed, detected))
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_google_translate_extracts_segments_and_lang() {
        let sample = json!([
            [
                ["Merhaba ", "Hello ", null, null, 1],
                ["dünya!", "world!", null, null, 1]
            ],
            null,
            "en"
        ]);
        let (tr, lang) = parse_google_translate_response(&sample).unwrap();
        assert_eq!(tr, "Merhaba dünya!");
        assert_eq!(lang, "EN");
    }
}

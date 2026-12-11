use serde::Deserialize;
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub struct LyricLine {
    pub start_secs: f64,
    pub end_secs: Option<f64>,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyricsStatus {
    Idle,
    Loading,
    Ready,
    NotFound,
}

#[derive(Debug, Clone)]
pub struct LyricsSnapshot {
    pub track_key: String,
    pub status: LyricsStatus,
    pub source_label: String,
    pub lines: Vec<LyricLine>,
}

impl Default for LyricsSnapshot {
    fn default() -> Self {
        Self {
            track_key: String::new(),
            status: LyricsStatus::Idle,
            source_label: String::new(),
            lines: Vec::new(),
        }
    }
}

impl LyricsSnapshot {
    pub fn active_index(&self, pos_secs: f64) -> Option<usize> {
        active_line_index(&self.lines, pos_secs)
    }
}

#[derive(Debug, Clone)]
pub struct LyricsRequest {
    pub track_key: String,
    pub title: String,
    pub artist: String,
    pub source_app: String,
    pub duration_secs: f64,
    pub force_retry: bool,
}

pub fn active_line_index(lines: &[LyricLine], pos_secs: f64) -> Option<usize> {
    if lines.is_empty() {
        return None;
    }
    // Slight +0.15s lookahead feels crisp and synchronized with vocals
    let t = pos_secs + 0.15;
    let mut best: Option<usize> = None;
    for (i, line) in lines.iter().enumerate() {
        if line.start_secs <= t {
            best = Some(i);
        } else {
            break;
        }
    }
    best.or(Some(0))
}

pub fn spawn_lyrics_worker(
    state: Arc<Mutex<LyricsSnapshot>>,
    notify_redraw: Arc<dyn Fn() + Send + Sync>,
) -> Sender<LyricsRequest> {
    let (tx, rx) = mpsc::channel::<LyricsRequest>();
    std::thread::Builder::new()
        .name("lyrics-worker".into())
        .spawn(move || run_lyrics_loop(rx, state, notify_redraw))
        .ok();
    tx
}

fn run_lyrics_loop(
    rx: Receiver<LyricsRequest>,
    state: Arc<Mutex<LyricsSnapshot>>,
    notify_redraw: Arc<dyn Fn() + Send + Sync>,
) {
    let mut cache: HashMap<String, LyricsSnapshot> = HashMap::new();
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(8))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36")
        .build();

    while let Ok(mut req) = rx.recv() {
        // Drain any queued newer requests so we only fetch the latest track
        while let Ok(newer) = rx.try_recv() {
            req = newer;
        }

        if req.track_key.is_empty() || (req.title.trim().is_empty() && req.artist.trim().is_empty())
        {
            let mut g = state.lock().unwrap();
            *g = LyricsSnapshot::default();
            drop(g);
            notify_redraw();
            continue;
        }

        if !req.force_retry {
            if let Some(cached) = cache.get(&req.track_key) {
                let mut g = state.lock().unwrap();
                *g = cached.clone();
                drop(g);
                notify_redraw();
                continue;
            }
        }

        {
            let mut g = state.lock().unwrap();
            g.track_key = req.track_key.clone();
            g.status = LyricsStatus::Loading;
            g.source_label.clear();
            g.lines.clear();
        }
        notify_redraw();

        let resolved = resolve_lyrics_or_subtitles(&agent, &req);

        // Keep cache bounded
        if cache.len() > 64 {
            cache.clear();
        }
        cache.insert(req.track_key.clone(), resolved.clone());

        {
            let mut g = state.lock().unwrap();
            if g.track_key == req.track_key {
                *g = resolved;
            }
        }
        notify_redraw();
    }
}

fn is_browser_source(source_app: &str) -> bool {
    let s = source_app.to_ascii_lowercase();
    s.contains("chrome")
        || s.contains("brave")
        || s.contains("msedge")
        || s.contains("edge")
        || s.contains("firefox")
        || s.contains("opera")
        || s.contains("vivaldi")
        || s.contains("arc")
        || s.contains("youtube")
}

fn resolve_lyrics_or_subtitles(agent: &ureq::Agent, req: &LyricsRequest) -> LyricsSnapshot {
    let (clean_artist, clean_track) = clean_track_query(&req.title, &req.artist);

    // 1. Try synced music lyrics via LRCLIB (works for Spotify, YouTube Music, YouTube songs, etc.)
    if let Some(lines) = fetch_lrclib(agent, &clean_artist, &clean_track, req.duration_secs) {
        if !lines.is_empty() {
            return LyricsSnapshot {
                track_key: req.track_key.clone(),
                status: LyricsStatus::Ready,
                source_label: "LRCLIB".to_string(),
                lines,
            };
        }
    }

    // 2. Try YouTube Turkish subtitles (native `tr` or YouTube `tlang=tr` auto-translation)
    if is_browser_source(&req.source_app) || req.source_app.is_empty() {
        if let Some((lines, label)) =
            fetch_youtube_tr_subtitles(agent, &req.title, &req.artist, req.duration_secs)
        {
            if !lines.is_empty() {
                return LyricsSnapshot {
                    track_key: req.track_key.clone(),
                    status: LyricsStatus::Ready,
                    source_label: label,
                    lines,
                };
            }
        }
    }

    LyricsSnapshot {
        track_key: req.track_key.clone(),
        status: LyricsStatus::NotFound,
        source_label: String::new(),
        lines: Vec::new(),
    }
}

pub fn clean_track_query(title: &str, artist: &str) -> (String, String) {
    let mut t = title.trim().to_string();
    // Drop trailing pipe metadata e.g. "Song Name | Channel"
    if let Some(idx) = t.find(" | ") {
        t.truncate(idx);
    }
    // Strip common noise in parentheses / brackets
    let noise = [
        "(official video)",
        "(official music video)",
        "(official audio)",
        "(official lyric video)",
        "(lyric video)",
        "(lyrics)",
        "(audio)",
        "(hd)",
        "(4k)",
        "[official video]",
        "[official music video]",
        "[official audio]",
        "[lyrics]",
        "[4k]",
        "[hd]",
        "(resmi klip)",
        "(resmi video)",
        "(klip)",
    ];
    loop {
        let lower = t.to_ascii_lowercase();
        let mut removed = false;
        for n in &noise {
            if let Some(pos) = lower.find(n) {
                t.replace_range(pos..pos + n.len(), "");
                removed = true;
                break;
            }
        }
        if !removed {
            break;
        }
    }
    t = t.split_whitespace().collect::<Vec<_>>().join(" ");

    let mut a = artist
        .trim()
        .replace(" - Topic", "")
        .replace("VEVO", "")
        .trim()
        .to_string();

    // If title itself is "Artist - Song", prefer splitting it
    if let Some((left, right)) = t.split_once(" - ") {
        let l = left.trim();
        let r = right.trim();
        if !l.is_empty() && !r.is_empty() {
            a = l.to_string();
            t = r.to_string();
        }
    }

    (a, t)
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

#[derive(Deserialize)]
struct LrcLibItem {
    #[serde(rename = "syncedLyrics")]
    synced_lyrics: Option<String>,
    duration: Option<f64>,
}

fn fetch_lrclib(
    agent: &ureq::Agent,
    artist: &str,
    track: &str,
    duration_secs: f64,
) -> Option<Vec<LyricLine>> {
    if track.is_empty() {
        return None;
    }

    // 1. Direct exact get if artist is known
    if !artist.is_empty() {
        let mut url = format!(
            "https://lrclib.net/api/get?track_name={}&artist_name={}",
            url_encode(track),
            url_encode(artist)
        );
        if duration_secs > 10.0 {
            url.push_str(&format!("&duration={:.0}", duration_secs.round()));
        }
        if let Ok(resp) = agent.get(&url).call() {
            if let Ok(item) = resp.into_json::<LrcLibItem>() {
                if let Some(lrc) = item.synced_lyrics {
                    let parsed = parse_lrc(&lrc);
                    if !parsed.is_empty() {
                        return Some(parsed);
                    }
                }
            }
        }
    }

    // 2. Fallback search endpoint
    let query = if artist.is_empty() {
        track.to_string()
    } else {
        format!("{artist} {track}")
    };
    let search_url = format!("https://lrclib.net/api/search?q={}", url_encode(&query));
    let resp = agent.get(&search_url).call().ok()?;
    let items: Vec<LrcLibItem> = resp.into_json().ok()?;

    let mut best: Option<(f64, Vec<LyricLine>)> = None;
    for item in items {
        let Some(lrc) = item.synced_lyrics else {
            continue;
        };
        let parsed = parse_lrc(&lrc);
        if parsed.is_empty() {
            continue;
        }
        let diff = match (item.duration, duration_secs > 10.0) {
            (Some(d), true) => (d - duration_secs).abs(),
            _ => 0.0,
        };
        if best.as_ref().map(|(bd, _)| diff < *bd).unwrap_or(true) {
            best = Some((diff, parsed));
        }
    }
    best.map(|(_, lines)| lines)
}

pub fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for raw_line in lrc.lines() {
        let mut rest = raw_line.trim();
        if rest.is_empty() {
            continue;
        }
        let mut timestamps = Vec::new();
        while rest.starts_with('[') {
            let Some(close) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..close];
            if let Some(secs) = parse_lrc_timestamp(tag) {
                timestamps.push(secs);
                rest = rest[close + 1..].trim_start();
            } else {
                break;
            }
        }
        let text = rest.trim();
        if text.is_empty() || timestamps.is_empty() {
            continue;
        }
        for ts in timestamps {
            lines.push(LyricLine {
                start_secs: ts,
                end_secs: None,
                text: text.to_string(),
            });
        }
    }
    lines.sort_by(|a, b| {
        a.start_secs
            .partial_cmp(&b.start_secs)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    lines
}

fn parse_lrc_timestamp(tag: &str) -> Option<f64> {
    let (m_str, s_str) = tag.split_once(':')?;
    let mins: f64 = m_str.trim().parse().ok()?;
    let secs: f64 = s_str.trim().parse().ok()?;
    if mins < 0.0 || secs < 0.0 {
        return None;
    }
    Some(mins * 60.0 + secs)
}

// ============================================================================
// YouTube Turkish Subtitles (captionTracks + fmt=json3)
// ============================================================================

#[derive(Deserialize)]
struct YtCaptionTrack {
    #[serde(rename = "baseUrl")]
    base_url: String,
    #[serde(rename = "languageCode")]
    language_code: String,
}

#[derive(Deserialize)]
struct YtJson3 {
    events: Option<Vec<YtEvent>>,
}

#[derive(Deserialize)]
struct YtEvent {
    #[serde(rename = "tStartMs")]
    t_start_ms: Option<u64>,
    #[serde(rename = "dDurationMs")]
    d_duration_ms: Option<u64>,
    segs: Option<Vec<YtSeg>>,
}

#[derive(Deserialize)]
struct YtSeg {
    utf8: Option<String>,
}

fn fetch_youtube_tr_subtitles(
    agent: &ureq::Agent,
    title: &str,
    artist: &str,
    _duration_secs: f64,
) -> Option<(Vec<LyricLine>, String)> {
    let q = if artist.trim().is_empty() {
        title.trim().to_string()
    } else {
        format!("{} {}", title.trim(), artist.trim())
    };
    if q.is_empty() {
        return None;
    }

    let search_url = format!(
        "https://www.youtube.com/results?search_query={}",
        url_encode(&q)
    );
    let html = agent
        .get(&search_url)
        .set("Accept-Language", "tr-TR,tr;q=0.9,en;q=0.5")
        .call()
        .ok()?
        .into_string()
        .ok()?;

    let video_ids = extract_youtube_video_ids(&html, 3);
    for vid in video_ids {
        let watch_url = format!("https://www.youtube.com/watch?v={vid}&hl=tr");
        let Ok(resp) = agent
            .get(&watch_url)
            .set("Accept-Language", "tr-TR,tr;q=0.9,en;q=0.5")
            .call()
        else {
            continue;
        };
        let Ok(watch_html) = resp.into_string() else {
            continue;
        };
        let Some(tracks_json) = extract_json_array_after(&watch_html, "\"captionTracks\":") else {
            continue;
        };
        let Ok(tracks) = serde_json::from_str::<Vec<YtCaptionTrack>>(&tracks_json) else {
            continue;
        };
        if tracks.is_empty() {
            continue;
        }

        // Prefer native Turkish track; otherwise translate first available track to Turkish
        let (cap_url, label) = if let Some(tr) = tracks
            .iter()
            .find(|t| t.language_code.eq_ignore_ascii_case("tr") || t.language_code.starts_with("tr-"))
        {
            (format!("{}&fmt=json3", tr.base_url), "YouTube TR".to_string())
        } else {
            let base = &tracks[0].base_url;
            (
                format!("{base}&tlang=tr&fmt=json3"),
                "YouTube TR (Çeviri)".to_string(),
            )
        };

        let Ok(cap_resp) = agent.get(&cap_url).call() else {
            continue;
        };
        let Ok(cap_body) = cap_resp.into_string() else {
            continue;
        };
        let parsed = parse_youtube_json3(&cap_body);
        if !parsed.is_empty() {
            return Some((parsed, label));
        }
    }
    None
}

fn extract_youtube_video_ids(html: &str, max_count: usize) -> Vec<String> {
    let mut ids = Vec::new();
    let needle = "\"videoId\":\"";
    let mut rest = html;
    while let Some(pos) = rest.find(needle) {
        let after = &rest[pos + needle.len()..];
        if after.len() >= 11 {
            let cand = &after[..11];
            if cand
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                && !ids.iter().any(|x| x == cand)
            {
                ids.push(cand.to_string());
                if ids.len() >= max_count {
                    break;
                }
            }
        }
        rest = after;
    }
    ids
}

fn extract_json_array_after(haystack: &str, marker: &str) -> Option<String> {
    let pos = haystack.find(marker)?;
    let bytes = haystack[pos + marker.len()..].as_bytes();
    let start = bytes.iter().position(|&b| b == b'[')?;
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escaped = false;
    for (i, &b) in bytes[start..].iter().enumerate() {
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return std::str::from_utf8(&bytes[start..=start + i])
                        .ok()
                        .map(|s| s.to_string());
                }
            }
            _ => {}
        }
    }
    None
}

pub fn parse_youtube_json3(raw: &str) -> Vec<LyricLine> {
    let Ok(doc) = serde_json::from_str::<YtJson3>(raw) else {
        return Vec::new();
    };
    let Some(events) = doc.events else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for ev in events {
        let Some(start_ms) = ev.t_start_ms else {
            continue;
        };
        let Some(segs) = ev.segs else {
            continue;
        };
        let mut text = String::new();
        for seg in segs {
            if let Some(u) = seg.utf8 {
                text.push_str(&u);
            }
        }
        let cleaned = text.replace('\n', " ").split_whitespace().collect::<Vec<_>>().join(" ");
        if cleaned.is_empty() {
            continue;
        }
        let start_secs = start_ms as f64 / 1000.0;
        let end_secs = ev.d_duration_ms.map(|d| (start_ms + d) as f64 / 1000.0);
        lines.push(LyricLine {
            start_secs,
            end_secs,
            text: cleaned,
        });
    }
    lines.sort_by(|a, b| {
        a.start_secs
            .partial_cmp(&b.start_secs)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_youtube_title_splits_artist_and_track() {
        let (a, t) = clean_track_query("Mabel Matiz - Antidepresan (Official Video) [4K]", "Netd Müzik");
        assert_eq!(a, "Mabel Matiz");
        assert_eq!(t, "Antidepresan");
    }

    #[test]
    fn parse_lrc_timestamps_and_active_lookup() {
        let sample = "[ar:Test]\n[00:12.50] İlk satır\n[00:18.00] İkinci satır\n[01:02.25] Üçüncü satır";
        let lines = parse_lrc(sample);
        assert_eq!(lines.len(), 3);
        assert!((lines[0].start_secs - 12.5).abs() < 0.01);
        assert_eq!(lines[1].text, "İkinci satır");
        assert!((lines[2].start_secs - 62.25).abs() < 0.01);

        assert_eq!(active_line_index(&lines, 13.0), Some(0));
        assert_eq!(active_line_index(&lines, 18.0), Some(1));
        assert_eq!(active_line_index(&lines, 65.0), Some(2));
    }

    #[test]
    fn parse_youtube_json3_subtitles() {
        let json = r#"{
            "events": [
                { "tStartMs": 1200, "dDurationMs": 2400, "segs": [{ "utf8": "Merhaba " }, { "utf8": "dünya\n" }] },
                { "tStartMs": 4500, "dDurationMs": 2000, "segs": [{ "utf8": "Türkçe altyazı testi" }] }
            ]
        }"#;
        let lines = parse_youtube_json3(json);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "Merhaba dünya");
        assert!((lines[0].start_secs - 1.2).abs() < 0.001);
        assert_eq!(lines[1].text, "Türkçe altyazı testi");
    }
}

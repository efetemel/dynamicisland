use chrono::{DateTime, Datelike, Duration as ChronoDuration, Local, NaiveDate, Timelike};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct MatchFixture {
    pub league_id: String,
    pub league_label: String,
    pub home_name: String,
    pub home_abbr: String,
    pub home_color: String,
    pub home_logo: String,
    pub home_score: String,
    pub away_name: String,
    pub away_abbr: String,
    pub away_color: String,
    pub away_logo: String,
    pub away_score: String,
    pub time_label: String,
    pub state: String, // "pre" | "in" | "post"
    pub status_detail: String,
    pub kickoff_ts: i64,
}

#[derive(Debug, Clone)]
pub struct FixturesSnapshot {
    pub loading: bool,
    pub error: Option<String>,
    pub matches: Vec<MatchFixture>,
}

impl Default for FixturesSnapshot {
    fn default() -> Self {
        Self {
            loading: true,
            error: None,
            matches: Vec::new(),
        }
    }
}

#[derive(Clone)]
pub struct FixturesHandle {
    state: Arc<Mutex<FixturesSnapshot>>,
    logos: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    wake: Arc<(Mutex<bool>, Condvar)>,
}

impl FixturesHandle {
    pub fn start(notify_redraw: Option<Arc<dyn Fn() + Send + Sync>>) -> Self {
        let state = Arc::new(Mutex::new(FixturesSnapshot::default()));
        let logos = Arc::new(Mutex::new(HashMap::<String, Vec<u8>>::new()));
        let wake = Arc::new((Mutex::new(false), Condvar::new()));

        let state_bg = state.clone();
        let logos_bg = logos.clone();
        let wake_bg = wake.clone();

        std::thread::Builder::new()
            .name("fixtures-worker".into())
            .spawn(move || {
                let agent = ureq::AgentBuilder::new()
                    .timeout_connect(Duration::from_secs(6))
                    .timeout_read(Duration::from_secs(10))
                    .user_agent(concat!("DynamicIsland/", env!("CARGO_PKG_VERSION")))
                    .build();

                loop {
                    let fetched = fetch_all_leagues(&agent);
                    let logo_urls: Vec<String> = {
                        let mut s = state_bg.lock().unwrap();
                        s.loading = false;
                        match fetched {
                            Ok(matches) => {
                                let mut urls = Vec::new();
                                for m in &matches {
                                    if !m.home_logo.is_empty() && !urls.contains(&m.home_logo) {
                                        urls.push(m.home_logo.clone());
                                    }
                                    if !m.away_logo.is_empty() && !urls.contains(&m.away_logo) {
                                        urls.push(m.away_logo.clone());
                                    }
                                }
                                s.matches = matches;
                                s.error = None;
                                urls
                            }
                            Err(err) => {
                                if s.matches.is_empty() {
                                    s.error = Some(err);
                                }
                                Vec::new()
                            }
                        }
                    };
                    if let Some(ref cb) = notify_redraw {
                        cb();
                    }

                    // Download any uncached team logo PNGs in the background (bounded cache <= 80 logos)
                    let mut downloaded_since_notify = 0usize;
                    for url in logo_urls {
                        if logos_bg
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .contains_key(&url)
                        {
                            continue;
                        }
                        if let Ok(resp) = agent.get(&url).call() {
                            let mut buf = Vec::new();
                            if resp.into_reader().take(256 * 1024).read_to_end(&mut buf).is_ok()
                                && !buf.is_empty()
                            {
                                let mut map = logos_bg.lock().unwrap_or_else(|e| e.into_inner());
                                if map.len() >= 80 {
                                    if let Some(evict_key) = map.keys().next().cloned() {
                                        map.remove(&evict_key);
                                    }
                                }
                                map.insert(url, buf);
                                drop(map);
                                downloaded_since_notify += 1;
                                if downloaded_since_notify >= 6 {
                                    downloaded_since_notify = 0;
                                    if let Some(ref cb) = notify_redraw {
                                        cb();
                                    }
                                }
                            }
                        }
                    }
                    if downloaded_since_notify > 0 {
                        if let Some(ref cb) = notify_redraw {
                            cb();
                        }
                    }

                    let (lock, cvar) = &*wake_bg;
                    let mut triggered = lock.lock().unwrap();
                    if !*triggered {
                        let (guard, _) = cvar
                            .wait_timeout(triggered, Duration::from_secs(600))
                            .unwrap();
                        triggered = guard;
                    }
                    *triggered = false;
                }
            })
            .ok();

        Self { state, logos, wake }
    }

    #[cfg(test)]
    pub fn from_snapshot(snap: FixturesSnapshot) -> Self {
        Self {
            state: Arc::new(Mutex::new(snap)),
            logos: Arc::new(Mutex::new(HashMap::new())),
            wake: Arc::new((Mutex::new(false), Condvar::new())),
        }
    }

    pub fn snapshot(&self) -> FixturesSnapshot {
        self.state.lock().unwrap().clone()
    }

    pub fn copy_new_logos<V>(&self, decoded: &HashMap<String, V>) -> Vec<(String, Vec<u8>)> {
        let guard = self.logos.lock().unwrap();
        let mut out = Vec::new();
        for (url, bytes) in guard.iter() {
            if !decoded.contains_key(url) {
                out.push((url.clone(), bytes.clone()));
            }
        }
        out
    }

    pub fn request_refresh(&self) {
        {
            let mut s = self.state.lock().unwrap();
            if s.matches.is_empty() {
                s.loading = true;
            }
        }
        let (lock, cvar) = &*self.wake;
        let mut triggered = lock.lock().unwrap();
        *triggered = true;
        cvar.notify_one();
    }
}

const LEAGUES: [(&str, &str, &str); 3] = [
    ("tur.1", "sl", "SÜPER LİG"),
    ("uefa.champions", "ucl", "UCL"),
    ("uefa.europa", "uel", "UEL"),
];

fn fetch_all_leagues(agent: &ureq::Agent) -> Result<Vec<MatchFixture>, String> {
    let today = Local::now().date_naive();
    let end = today + ChronoDuration::days(7);

    let mut all = Vec::new();
    let mut seen = HashSet::<(String, String, String, i64)>::new();
    let mut ok_count = 0usize;
    let mut last_err = String::new();

    for (slug, league_id, league_label) in LEAGUES {
        let base_url = format!(
            "https://site.api.espn.com/apis/site/v2/sports/soccer/{}/scoreboard",
            slug
        );
        match agent.get(&base_url).call() {
            Ok(resp) => match resp.into_json::<Value>() {
                Ok(json) => {
                    ok_count += 1;
                    let cal_dates = extract_upcoming_calendar_dates(&json, today, end);
                    for m in parse_espn_scoreboard(&json, league_id, league_label, today) {
                        if is_within_window(&m, today, end) {
                            let key = (
                                m.league_id.clone(),
                                m.home_abbr.clone(),
                                m.away_abbr.clone(),
                                m.kickoff_ts,
                            );
                            if seen.insert(key) {
                                all.push(m);
                            }
                        }
                    }
                    for d in cal_dates {
                        let day_url = format!(
                            "{}?dates={:04}{:02}{:02}",
                            base_url,
                            d.year(),
                            d.month(),
                            d.day()
                        );
                        if let Ok(r2) = agent.get(&day_url).call() {
                            if let Ok(j2) = r2.into_json::<Value>() {
                                for m in parse_espn_scoreboard(&j2, league_id, league_label, today) {
                                    if is_within_window(&m, today, end) {
                                        let key = (
                                            m.league_id.clone(),
                                            m.home_abbr.clone(),
                                            m.away_abbr.clone(),
                                            m.kickoff_ts,
                                        );
                                        if seen.insert(key) {
                                            all.push(m);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Err(e) => last_err = format!("JSON hatası: {}", e),
            },
            Err(e) => last_err = format!("Bağlantı hatası: {}", e),
        }
    }

    if ok_count == 0 {
        return Err(if last_err.is_empty() {
            "Fikstür verisi alınamadı".to_string()
        } else {
            last_err
        });
    }

    all.sort_by(|a, b| {
        state_rank(&a.state)
            .cmp(&state_rank(&b.state))
            .then_with(|| a.kickoff_ts.cmp(&b.kickoff_ts))
    });

    Ok(all)
}

fn is_within_window(m: &MatchFixture, today: NaiveDate, end: NaiveDate) -> bool {
    if m.state == "in" {
        return true;
    }
    if m.kickoff_ts <= 0 {
        return false;
    }
    let Some(dt_utc) = DateTime::from_timestamp(m.kickoff_ts, 0) else {
        return false;
    };
    let d = dt_utc.with_timezone(&Local).date_naive();
    d >= today && d <= end
}

pub fn extract_upcoming_calendar_dates(
    json: &Value,
    today: NaiveDate,
    end: NaiveDate,
) -> Vec<NaiveDate> {
    let mut dates = Vec::new();
    let Some(cal) = json
        .get("leagues")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|l| l.get("calendar"))
        .and_then(|v| v.as_array())
    else {
        return dates;
    };

    for entry in cal {
        let Some(s) = entry.as_str() else {
            continue;
        };
        if let Some(prefix) = s.get(..10) {
            if let Ok(d) = NaiveDate::parse_from_str(prefix, "%Y-%m-%d") {
                if d >= today && d <= end && !dates.contains(&d) {
                    dates.push(d);
                }
            }
        }
    }
    dates
}

fn state_rank(state: &str) -> u8 {
    match state {
        "in" => 0,
        "pre" => 1,
        _ => 2,
    }
}

pub fn parse_espn_scoreboard(
    json: &Value,
    league_id: &str,
    league_label: &str,
    today: NaiveDate,
) -> Vec<MatchFixture> {
    let mut out = Vec::new();
    let Some(events) = json.get("events").and_then(|v| v.as_array()) else {
        return out;
    };

    for ev in events {
        let Some(comp) = ev
            .get("competitions")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
        else {
            continue;
        };

        let Some(competitors) = comp.get("competitors").and_then(|v| v.as_array()) else {
            continue;
        };

        let home = competitors
            .iter()
            .find(|c| c.get("homeAway").and_then(|v| v.as_str()) == Some("home"));
        let away = competitors
            .iter()
            .find(|c| c.get("homeAway").and_then(|v| v.as_str()) == Some("away"));

        let (Some(home), Some(away)) = (home, away) else {
            continue;
        };

        let (home_name, home_abbr, home_color, home_logo, home_score) =
            parse_competitor(home, "#3B82F6");
        let (away_name, away_abbr, away_color, away_logo, away_score) =
            parse_competitor(away, "#64748B");

        let status = comp.get("status").or_else(|| ev.get("status"));
        let state = status
            .and_then(|s| s.get("type"))
            .and_then(|t| t.get("state"))
            .and_then(|v| v.as_str())
            .unwrap_or("pre")
            .to_string();

        let short_detail = status
            .and_then(|s| s.get("type"))
            .and_then(|t| t.get("shortDetail"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let display_clock = status
            .and_then(|s| s.get("displayClock"))
            .and_then(|v| v.as_str())
            .unwrap_or("");

        let status_detail = match state.as_str() {
            "in" => {
                if short_detail.eq_ignore_ascii_case("HT") {
                    "İY".to_string()
                } else if !display_clock.is_empty() {
                    if display_clock.ends_with('\'') {
                        display_clock.to_string()
                    } else {
                        format!("{}'", display_clock)
                    }
                } else if !short_detail.is_empty() {
                    short_detail.to_string()
                } else {
                    "CANLI".to_string()
                }
            }
            "post" => "MS".to_string(),
            _ => String::new(),
        };

        let raw_date = comp
            .get("date")
            .or_else(|| ev.get("date"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let (kickoff_ts, time_label) = format_kickoff(raw_date, today);

        out.push(MatchFixture {
            league_id: league_id.to_string(),
            league_label: league_label.to_string(),
            home_name,
            home_abbr,
            home_color,
            home_logo,
            home_score,
            away_name,
            away_abbr,
            away_color,
            away_logo,
            away_score,
            time_label,
            state,
            status_detail,
            kickoff_ts,
        });
    }

    out
}

fn parse_competitor(
    comp: &Value,
    fallback_color: &str,
) -> (String, String, String, String, String) {
    let team = comp.get("team");
    let name = team
        .and_then(|t| {
            t.get("shortDisplayName")
                .or_else(|| t.get("displayName"))
                .or_else(|| t.get("name"))
        })
        .and_then(|v| v.as_str())
        .unwrap_or("Takım")
        .trim()
        .to_string();

    let abbr = team
        .and_then(|t| t.get("abbreviation"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            name.chars()
                .filter(|c| c.is_alphanumeric())
                .take(3)
                .collect::<String>()
                .to_uppercase()
        });

    let primary_hex = team
        .and_then(|t| t.get("color"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| is_valid_hex6(s));
    let alt_hex = team
        .and_then(|t| t.get("alternateColor"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| is_valid_hex6(s));

    let chosen = match primary_hex {
        Some(h) if !h.eq_ignore_ascii_case("000000") && !h.eq_ignore_ascii_case("010101") => {
            format!("#{}", h)
        }
        Some(_) => alt_hex
            .map(|h| format!("#{}", h))
            .unwrap_or_else(|| fallback_color.to_string()),
        None => alt_hex
            .map(|h| format!("#{}", h))
            .unwrap_or_else(|| fallback_color.to_string()),
    };

    let logo = team
        .and_then(|t| t.get("logo"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    let score = comp
        .get("score")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    (name, abbr, chosen, logo, score)
}

fn is_valid_hex6(s: &str) -> bool {
    let clean = s.trim_start_matches('#');
    clean.len() == 6 && clean.chars().all(|c| c.is_ascii_hexdigit())
}

fn format_kickoff(raw: &str, today: NaiveDate) -> (i64, String) {
    let normalized = normalize_espn_iso(raw);
    let Ok(dt_utc) = DateTime::parse_from_rfc3339(&normalized) else {
        return (0, "--:--".to_string());
    };
    let local = dt_utc.with_timezone(&Local);
    let date = local.date_naive();
    let hhmm = format!("{:02}:{:02}", local.hour(), local.minute());

    let label = if date == today {
        format!("Bugün {}", hhmm)
    } else if date == today + ChronoDuration::days(1) {
        format!("Yarın {}", hhmm)
    } else {
        format!("{} {} · {}", date.day(), tr_month_short(date.month()), hhmm)
    };

    (dt_utc.timestamp(), label)
}

fn normalize_espn_iso(raw: &str) -> String {
    let s = raw.trim();
    // ESPN frequently returns "YYYY-MM-DDTHH:MMZ" without seconds
    if s.len() == 17 && s.ends_with('Z') && s.as_bytes().get(10) == Some(&b'T') {
        format!("{}:00Z", &s[..16])
    } else {
        s.to_string()
    }
}

fn tr_month_short(m: u32) -> &'static str {
    match m {
        1 => "Oca",
        2 => "Şub",
        3 => "Mar",
        4 => "Nis",
        5 => "May",
        6 => "Haz",
        7 => "Tem",
        8 => "Ağu",
        9 => "Eyl",
        10 => "Eki",
        11 => "Kas",
        12 => "Ara",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_espn_scoreboard_extracts_upcoming_and_live_matches() {
        let sample = json!({
            "events": [
                {
                    "date": "2026-12-15T17:00Z",
                    "competitions": [{
                        "date": "2026-12-15T17:00Z",
                        "status": {
                            "displayClock": "0'",
                            "type": { "state": "pre", "shortDetail": "12/15 - 12:00 PM EST" }
                        },
                        "competitors": [
                            {
                                "homeAway": "home",
                                "score": "0",
                                "team": {
                                    "shortDisplayName": "Galatasaray",
                                    "abbreviation": "GS",
                                    "color": "a90432",
                                    "alternateColor": "fdb912"
                                }
                            },
                            {
                                "homeAway": "away",
                                "score": "0",
                                "team": {
                                    "shortDisplayName": "Fenerbahçe",
                                    "abbreviation": "FB",
                                    "color": "002d72",
                                    "alternateColor": "ffed00"
                                }
                            }
                        ]
                    }]
                },
                {
                    "date": "2026-12-12T18:00:00Z",
                    "competitions": [{
                        "date": "2026-12-12T18:00:00Z",
                        "status": {
                            "displayClock": "64'",
                            "type": { "state": "in", "shortDetail": "64'" }
                        },
                        "competitors": [
                            {
                                "homeAway": "home",
                                "score": "2",
                                "team": {
                                    "shortDisplayName": "Real Madrid",
                                    "abbreviation": "RMA",
                                    "color": "000000",
                                    "alternateColor": "febe10"
                                }
                            },
                            {
                                "homeAway": "away",
                                "score": "1",
                                "team": {
                                    "shortDisplayName": "Man City",
                                    "abbreviation": "MCI",
                                    "color": "6cabdd"
                                }
                            }
                        ]
                    }]
                }
            ]
        });

        let today = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
        let list = parse_espn_scoreboard(&sample, "sl", "SÜPER LİG", today);
        assert_eq!(list.len(), 2);

        assert_eq!(list[0].home_name, "Galatasaray");
        assert_eq!(list[0].home_abbr, "GS");
        assert_eq!(list[0].home_color, "#a90432");
        assert_eq!(list[0].away_name, "Fenerbahçe");
        assert_eq!(list[0].away_abbr, "FB");
        assert_eq!(list[0].state, "pre");
        assert!(list[0].time_label.contains("Ara"));

        // Pure black primary color should gracefully fall back to alternateColor
        assert_eq!(list[1].home_color, "#febe10");
        assert_eq!(list[1].home_score, "2");
        assert_eq!(list[1].away_score, "1");
        assert_eq!(list[1].state, "in");
        assert_eq!(list[1].status_detail, "64'");
    }
}

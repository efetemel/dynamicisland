use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

#[derive(Debug, Clone, Copy)]
pub struct MediaFilterConfig {
    pub filter_social: bool,
    pub ignore_browsers: bool,
}

impl Default for MediaFilterConfig {
    fn default() -> Self {
        Self {
            filter_social: true,
            ignore_browsers: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MediaSnapshot {
    pub has_session: bool,
    pub is_playing: bool,
    pub title: String,
    pub artist: String,
    pub source_app: String,
    pub position_secs: f64,
    pub position_updated_at: Option<Instant>,
    pub duration_secs: f64,
    pub thumbnail_bytes: Option<Arc<Vec<u8>>>,
    pub thumbnail_version: u64,
}

impl Default for MediaSnapshot {
    fn default() -> Self {
        Self {
            has_session: false,
            is_playing: false,
            title: String::new(),
            artist: String::new(),
            source_app: String::new(),
            position_secs: 0.0,
            position_updated_at: None,
            duration_secs: 0.0,
            thumbnail_bytes: None,
            thumbnail_version: 0,
        }
    }
}

impl MediaSnapshot {
    /// Clones metadata without duplicating thumbnail image bytes on every render frame.
    pub fn clone_meta(&self) -> Self {
        Self {
            has_session: self.has_session,
            is_playing: self.is_playing,
            title: self.title.clone(),
            artist: self.artist.clone(),
            source_app: self.source_app.clone(),
            position_secs: self.position_secs,
            position_updated_at: self.position_updated_at,
            duration_secs: self.duration_secs,
            thumbnail_bytes: None,
            thumbnail_version: self.thumbnail_version,
        }
    }

    pub fn live_position_secs(&self) -> f64 {
        if !self.is_playing {
            return self.position_secs.max(0.0);
        }
        let elapsed = self
            .position_updated_at
            .map(|t| t.elapsed().as_secs_f64())
            .unwrap_or(0.0);
        let pos = (self.position_secs + elapsed).max(0.0);
        if self.duration_secs > 0.1 {
            pos.min(self.duration_secs)
        } else {
            pos
        }
    }
}

#[derive(Debug, Clone)]
pub enum MediaCommand {
    TogglePlayPause,
    Next,
    Previous,
    SeekTo(f64),
    SeekRelative(f64),
}

pub fn spawn_media_worker(
    state: Arc<Mutex<MediaSnapshot>>,
    filter: Arc<Mutex<MediaFilterConfig>>,
    notify_redraw: Arc<dyn Fn() + Send + Sync>,
) -> Sender<MediaCommand> {
    let (tx, rx) = mpsc::channel::<MediaCommand>();
    std::thread::Builder::new()
        .name("smtc-worker".into())
        .spawn(move || {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            run_media_loop(rx, state, filter, notify_redraw);
        })
        .ok();
    tx
}

struct ThumbTracker {
    last_track_key: String,
    thumb_version: u64,
    last_thumb_hash: u64,
    prev_track_thumb_hash: u64,
    retry_left: u8,
}

impl ThumbTracker {
    fn new() -> Self {
        Self {
            last_track_key: String::new(),
            thumb_version: 0,
            last_thumb_hash: 0,
            prev_track_thumb_hash: 0,
            retry_left: 0,
        }
    }
}

fn run_media_loop(
    rx: Receiver<MediaCommand>,
    state: Arc<Mutex<MediaSnapshot>>,
    filter: Arc<Mutex<MediaFilterConfig>>,
    notify_redraw: Arc<dyn Fn() + Send + Sync>,
) {
    let manager = loop {
        match GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .and_then(|op| op.get())
        {
            Ok(m) => break m,
            Err(_) => {
                std::thread::sleep(Duration::from_secs(2));
            }
        }
    };

    let mut tracker = ThumbTracker::new();

    loop {
        let cur_filter = *filter.lock().unwrap_or_else(|e| e.into_inner());

        // Process all pending user media commands on the active filtered session
        while let Ok(cmd) = rx.try_recv() {
            if let Some((session, ..)) = pick_best_session(&manager, cur_filter) {
                handle_command(&session, cmd);
            }
        }

        let new_snap = read_best_session(&manager, cur_filter, &mut tracker, &state);
        let changed = {
            let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
            let diff = guard.has_session != new_snap.has_session
                || guard.is_playing != new_snap.is_playing
                || guard.title != new_snap.title
                || guard.artist != new_snap.artist
                || guard.thumbnail_version != new_snap.thumbnail_version
                || (guard.position_secs - new_snap.position_secs).abs() >= 0.5
                || (guard.duration_secs - new_snap.duration_secs).abs() >= 0.5;
            *guard = new_snap;
            diff
        };

        if changed {
            notify_redraw();
        }

        // Wait up to 400ms or wake immediately on a command
        if let Ok(cmd) = rx.recv_timeout(Duration::from_millis(400)) {
            let cur_filter = *filter.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((session, ..)) = pick_best_session(&manager, cur_filter) {
                handle_command(&session, cmd);
            }
        }
    }
}

pub fn is_browser_app(source_app: &str) -> bool {
    let s = source_app.to_ascii_lowercase();
    s.contains("chrome")
        || s.contains("brave")
        || s.contains("msedge")
        || s.contains("edge")
        || s.contains("firefox")
        || s.contains("opera")
        || s.contains("vivaldi")
        || s.contains("arc")
        || s.contains("zen")
        || s.contains("waterfox")
}

pub fn is_dedicated_media_app(source_app: &str) -> bool {
    let s = source_app.to_ascii_lowercase();
    s.contains("spotify")
        || s.contains("applemusic")
        || s.contains("itunes")
        || s.contains("vlc")
        || s.contains("foobar")
        || s.contains("aimp")
        || s.contains("musicbee")
        || s.contains("tidal")
        || s.contains("deezer")
        || s.contains("youtubemusic")
        || s.contains("zune")
}

pub fn should_filter_session(
    source_app: &str,
    title: &str,
    artist: &str,
    duration_secs: f64,
    filter: MediaFilterConfig,
) -> bool {
    let browser = is_browser_app(source_app);
    if browser && filter.ignore_browsers {
        return true;
    }
    if browser && filter.filter_social {
        // Filter out short auto-playing social/GIF clips (< 20s)
        if duration_secs > 0.5 && duration_secs < 20.0 {
            return true;
        }
        let combined = format!(
            "{} {}",
            title.to_ascii_lowercase(),
            artist.to_ascii_lowercase()
        );
        const BLOCKED_TOKENS: [&str; 14] = [
            "x.com",
            "twitter",
            " / x",
            "on x:",
            "instagram",
            "tiktok",
            "reddit",
            "facebook",
            "whatsapp",
            "discord",
            "reels",
            "#shorts",
            "shorts",
            "threads.net",
        ];
        if BLOCKED_TOKENS.iter().any(|tok| combined.contains(tok)) {
            return true;
        }
    }
    false
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn collect_sessions(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
) -> Vec<GlobalSystemMediaTransportControlsSession> {
    let mut out = Vec::new();
    if let Ok(list) = manager.GetSessions() {
        if let Ok(count) = list.Size() {
            for i in 0..count {
                if let Ok(s) = list.GetAt(i) {
                    out.push(s);
                }
            }
        }
    }
    if out.is_empty() {
        if let Ok(cur) = manager.GetCurrentSession() {
            out.push(cur);
        }
    }
    out
}

fn pick_best_session(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    filter: MediaFilterConfig,
) -> Option<(
    GlobalSystemMediaTransportControlsSession,
    windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
    bool,
    String,
    String,
    String,
)> {
    let sessions = collect_sessions(manager);
    let mut best: Option<(
        i32,
        GlobalSystemMediaTransportControlsSession,
        windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
        bool,
        String,
        String,
        String,
    )> = None;

    for session in sessions {
        let status = session
            .GetPlaybackInfo()
            .and_then(|info| info.PlaybackStatus())
            .unwrap_or(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed);
        if status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed
            || status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped
        {
            continue;
        }
        let is_playing =
            status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;

        let Ok(props) = session
            .TryGetMediaPropertiesAsync()
            .and_then(|op| op.get())
        else {
            continue;
        };
        let title = props.Title().map(|s| s.to_string_lossy()).unwrap_or_default();
        let artist = props
            .Artist()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        if title.is_empty() && artist.is_empty() {
            continue;
        }
        let source_app = session
            .SourceAppUserModelId()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        let duration_secs = session
            .GetTimelineProperties()
            .map(|tl| {
                let start = tl.StartTime().map(|t| t.Duration).unwrap_or(0);
                let end = tl.EndTime().map(|t| t.Duration).unwrap_or(0);
                ((end - start).max(0)) as f64 / 10_000_000.0
            })
            .unwrap_or(0.0);

        if should_filter_session(&source_app, &title, &artist, duration_secs, filter) {
            continue;
        }

        let dedicated = is_dedicated_media_app(&source_app);
        let score = match (is_playing, dedicated) {
            (true, true) => 4,
            (true, false) => 3,
            (false, true) => 2,
            (false, false) => 1,
        };
        if best.as_ref().map(|b| score > b.0).unwrap_or(true) {
            best = Some((score, session, props, is_playing, title, artist, source_app));
        }
    }

    best.map(|(_, s, p, playing, title, artist, app)| (s, p, playing, title, artist, app))
}

fn handle_command(session: &GlobalSystemMediaTransportControlsSession, cmd: MediaCommand) {
    match cmd {
        MediaCommand::TogglePlayPause => {
            if let Ok(op) = session.TryTogglePlayPauseAsync() {
                let _ = op.get();
            }
        }
        MediaCommand::Next => {
            if let Ok(op) = session.TrySkipNextAsync() {
                let _ = op.get();
            }
        }
        MediaCommand::Previous => {
            if let Ok(op) = session.TrySkipPreviousAsync() {
                let _ = op.get();
            }
        }
        MediaCommand::SeekTo(secs) => {
            let ticks = (secs.max(0.0) * 10_000_000.0) as i64;
            if let Ok(op) = session.TryChangePlaybackPositionAsync(ticks) {
                let _ = op.get();
            }
        }
        MediaCommand::SeekRelative(delta_secs) => {
            if let Ok(tl) = session.GetTimelineProperties() {
                if let (Ok(pos), Ok(end)) = (tl.Position(), tl.EndTime()) {
                    let start = tl.StartTime().map(|t| t.Duration).unwrap_or(0);
                    let cur = (pos.Duration as f64 / 10_000_000.0).max(0.0);
                    let min_s = (start as f64 / 10_000_000.0).max(0.0);
                    let max_s = (end.Duration as f64 / 10_000_000.0).max(min_s);
                    let target = if max_s > min_s {
                        (cur + delta_secs).clamp(min_s, max_s)
                    } else {
                        (cur + delta_secs).max(0.0)
                    };
                    let ticks = (target * 10_000_000.0) as i64;
                    if let Ok(op) = session.TryChangePlaybackPositionAsync(ticks) {
                        let _ = op.get();
                    }
                }
            }
        }
    }
}

fn read_best_session(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    filter: MediaFilterConfig,
    tracker: &mut ThumbTracker,
    prev_state: &Arc<Mutex<MediaSnapshot>>,
) -> MediaSnapshot {
    let Some((session, props, is_playing, title, artist, source_app)) =
        pick_best_session(manager, filter)
    else {
        tracker.last_track_key.clear();
        tracker.retry_left = 0;
        return MediaSnapshot::default();
    };

    let (position_secs, duration_secs) = session
        .GetTimelineProperties()
        .map(|tl| {
            let start = tl.StartTime().map(|t| t.Duration).unwrap_or(0);
            let end = tl.EndTime().map(|t| t.Duration).unwrap_or(0);
            let pos = tl.Position().map(|t| t.Duration).unwrap_or(0);
            let dur = ((end - start).max(0)) as f64 / 10_000_000.0;
            let cur = ((pos - start).max(0)) as f64 / 10_000_000.0;
            let clamped = if dur > 0.1 { cur.min(dur) } else { cur };
            (clamped, dur)
        })
        .unwrap_or((0.0, 0.0));

    let track_key = format!("{title}|{artist}|{source_app}");
    let browser = is_browser_app(&source_app);

    let thumbnail_bytes: Option<Arc<Vec<u8>>> = if track_key != tracker.last_track_key {
        tracker.prev_track_thumb_hash = tracker.last_thumb_hash;
        tracker.last_track_key = track_key;
        tracker.thumb_version = tracker.thumb_version.wrapping_add(1);

        let raw = read_thumbnail(&props);
        let new_hash = raw.as_deref().map(fnv1a_64).unwrap_or(0);
        // Chromium/Brave frequently emits the previous tab's stale thumbnail right on track switch
        if browser && new_hash != 0 && new_hash == tracker.prev_track_thumb_hash {
            tracker.retry_left = 4;
            None
        } else if raw.is_none() {
            tracker.retry_left = 3;
            None
        } else {
            tracker.last_thumb_hash = new_hash;
            tracker.retry_left = if browser { 2 } else { 0 };
            raw.map(Arc::new)
        }
    } else if tracker.retry_left > 0 {
        tracker.retry_left -= 1;
        let raw = read_thumbnail(&props);
        let new_hash = raw.as_deref().map(fnv1a_64).unwrap_or(0);
        if new_hash != 0
            && new_hash != tracker.last_thumb_hash
            && !(browser && new_hash == tracker.prev_track_thumb_hash)
        {
            tracker.last_thumb_hash = new_hash;
            tracker.thumb_version = tracker.thumb_version.wrapping_add(1);
            tracker.retry_left = 0;
            raw.map(Arc::new)
        } else {
            prev_state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .thumbnail_bytes
                .clone()
        }
    } else {
        prev_state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .thumbnail_bytes
            .clone()
    };

    let prev_pos = {
        let g = prev_state.lock().unwrap_or_else(|e| e.into_inner());
        (g.position_secs, g.position_updated_at, g.is_playing)
    };
    let position_updated_at = if (prev_pos.0 - position_secs).abs() >= 0.05
        || prev_pos.2 != is_playing
        || prev_pos.1.is_none()
    {
        Some(Instant::now())
    } else {
        prev_pos.1
    };

    MediaSnapshot {
        has_session: true,
        is_playing,
        title,
        artist,
        source_app,
        position_secs,
        position_updated_at,
        duration_secs,
        thumbnail_bytes,
        thumbnail_version: tracker.thumb_version,
    }
}

fn read_thumbnail(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<Vec<u8>> {
    let thumb_ref = props.Thumbnail().ok()?;
    let stream = thumb_ref.OpenReadAsync().ok()?.get().ok()?;
    let size_u64 = stream.Size().ok()?;
    if size_u64 == 0 || size_u64 > 4 * 1024 * 1024 {
        return None;
    }
    let size = size_u64 as u32;
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let loaded = reader.LoadAsync(size).ok()?.get().ok()?;
    let mut buf = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut buf).ok()?;
    Some(buf)
}

pub fn format_time(secs: f64) -> String {
    let total = secs.max(0.0) as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_filter_blocks_twitter_and_short_browser_clips() {
        let f = MediaFilterConfig {
            filter_social: true,
            ignore_browsers: false,
        };
        assert!(should_filter_session(
            "chrome.exe",
            "Breaking news video / X",
            "x.com",
            45.0,
            f
        ));
        assert!(should_filter_session(
            "brave.exe",
            "Funny meme clip",
            "SomePage",
            8.0,
            f
        ));
        assert!(!should_filter_session(
            "chrome.exe",
            "Mabel Matiz - Antidepresan",
            "YouTube",
            210.0,
            f
        ));
        assert!(!should_filter_session(
            "Spotify.exe",
            "Short Intro",
            "Artist",
            12.0,
            f
        ));

        let strict = MediaFilterConfig {
            filter_social: true,
            ignore_browsers: true,
        };
        assert!(should_filter_session(
            "chrome.exe",
            "Mabel Matiz - Antidepresan",
            "YouTube",
            210.0,
            strict
        ));
        assert!(!should_filter_session(
            "Spotify.exe",
            "Antidepresan",
            "Mabel Matiz",
            210.0,
            strict
        ));
    }
}

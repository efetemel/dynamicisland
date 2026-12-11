use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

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
    pub thumbnail_bytes: Option<Vec<u8>>,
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
    notify_redraw: Arc<dyn Fn() + Send + Sync>,
) -> Sender<MediaCommand> {
    let (tx, rx) = mpsc::channel::<MediaCommand>();
    std::thread::Builder::new()
        .name("smtc-worker".into())
        .spawn(move || {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            run_media_loop(rx, state, notify_redraw);
        })
        .ok();
    tx
}

fn run_media_loop(
    rx: Receiver<MediaCommand>,
    state: Arc<Mutex<MediaSnapshot>>,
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

    let mut last_track_key = String::new();
    let mut thumb_version: u64 = 0;

    loop {
        // Process all pending user media commands immediately
        while let Ok(cmd) = rx.try_recv() {
            if let Ok(session) = manager.GetCurrentSession() {
                handle_command(&session, cmd);
            }
        }

        let new_snap = read_current_session(&manager, &mut last_track_key, &mut thumb_version, &state);
        let changed = {
            let mut guard = state.lock().unwrap();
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
            if let Ok(session) = manager.GetCurrentSession() {
                handle_command(&session, cmd);
            }
        }
    }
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
            // 100-nanosecond ticks
            let ticks = (secs.max(0.0) * 10_000_000.0) as i64;
            if let Ok(op) = session.TryChangePlaybackPositionAsync(ticks) {
                let _ = op.get();
            }
        }
        MediaCommand::SeekRelative(delta_secs) => {
            if let Ok(tl) = session.GetTimelineProperties() {
                if let (Ok(pos), Ok(end)) = (tl.Position(), tl.EndTime()) {
                    let cur = pos.Duration as f64 / 10_000_000.0;
                    let max_s = (end.Duration as f64 / 10_000_000.0).max(0.0);
                    let target = (cur + delta_secs).clamp(0.0, max_s);
                    let ticks = (target * 10_000_000.0) as i64;
                    if let Ok(op) = session.TryChangePlaybackPositionAsync(ticks) {
                        let _ = op.get();
                    }
                }
            }
        }
    }
}

fn read_current_session(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    last_track_key: &mut String,
    thumb_version: &mut u64,
    prev_state: &Arc<Mutex<MediaSnapshot>>,
) -> MediaSnapshot {
    let Ok(session) = manager.GetCurrentSession() else {
        last_track_key.clear();
        return MediaSnapshot::default();
    };

    let playback_status = session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus())
        .unwrap_or(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed);

    if playback_status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed
        || playback_status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped
    {
        last_track_key.clear();
        return MediaSnapshot::default();
    }

    let is_playing =
        playback_status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;

    let props = match session
        .TryGetMediaPropertiesAsync()
        .and_then(|op| op.get())
    {
        Ok(p) => p,
        Err(_) => return MediaSnapshot::default(),
    };

    let title = props.Title().map(|s| s.to_string_lossy()).unwrap_or_default();
    let artist = props
        .Artist()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();

    if title.is_empty() && artist.is_empty() {
        return MediaSnapshot::default();
    }

    let source_app = session
        .SourceAppUserModelId()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();

    let (position_secs, duration_secs) = session
        .GetTimelineProperties()
        .map(|tl| {
            let start = tl.StartTime().map(|t| t.Duration).unwrap_or(0);
            let end = tl.EndTime().map(|t| t.Duration).unwrap_or(0);
            let pos = tl.Position().map(|t| t.Duration).unwrap_or(0);
            let dur = ((end - start).max(0)) as f64 / 10_000_000.0;
            let cur = ((pos - start).max(0)) as f64 / 10_000_000.0;
            (cur.min(dur.max(cur)), dur)
        })
        .unwrap_or((0.0, 0.0));

    let track_key = format!("{title}|{artist}|{source_app}");
    let thumbnail_bytes = if track_key != *last_track_key {
        *last_track_key = track_key;
        *thumb_version = thumb_version.wrapping_add(1);
        read_thumbnail(&props)
    } else {
        prev_state.lock().unwrap().thumbnail_bytes.clone()
    };

        let prev_pos = {
            let g = prev_state.lock().unwrap();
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
        thumbnail_version: *thumb_version,
    }
}

fn read_thumbnail(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<Vec<u8>> {
    let thumb_ref = props.Thumbnail().ok()?;
    let stream = thumb_ref.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()? as u32;
    if size == 0 || size > 4 * 1024 * 1024 {
        return None;
    }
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

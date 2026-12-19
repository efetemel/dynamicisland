use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerMode {
    Countdown,
    Stopwatch,
}

#[derive(Debug, Clone)]
pub struct TimerSnapshot {
    pub mode: TimerMode,
    pub running: bool,
    pub display_text: String,
    pub progress: f32, // 0.0..=1.0 for countdown
    pub preset_mins: u32,
    pub lap_text: String,
    pub finished: bool,
}

struct TimerInner {
    mode: TimerMode,
    running: bool,
    preset_secs: u64,
    remaining_ms: u64,
    elapsed_ms: u64,
    last_anchor: Option<Instant>,
    lap_text: String,
    finished: bool,
    pending_alert: Option<String>,
}

impl Default for TimerInner {
    fn default() -> Self {
        Self {
            mode: TimerMode::Countdown,
            running: false,
            preset_secs: 15 * 60,
            remaining_ms: 15 * 60 * 1000,
            elapsed_ms: 0,
            last_anchor: None,
            lap_text: String::new(),
            finished: false,
            pending_alert: None,
        }
    }
}

#[derive(Clone)]
pub struct TimerHandle {
    inner: Arc<Mutex<TimerInner>>,
}

impl TimerHandle {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(TimerInner::default())),
        }
    }

    pub fn snapshot(&self) -> TimerSnapshot {
        let mut s = self.inner.lock().unwrap();
        advance(&mut s);

        let total_secs = match s.mode {
            TimerMode::Countdown => (s.remaining_ms + 999) / 1000,
            TimerMode::Stopwatch => s.elapsed_ms / 1000,
        };
        let display_text = format_hms(total_secs);
        let progress = match s.mode {
            TimerMode::Countdown => {
                let total_ms = (s.preset_secs * 1000).max(1) as f32;
                (1.0 - (s.remaining_ms as f32 / total_ms)).clamp(0.0, 1.0)
            }
            TimerMode::Stopwatch => ((s.elapsed_ms % 60_000) as f32 / 60_000.0).clamp(0.0, 1.0),
        };

        TimerSnapshot {
            mode: s.mode,
            running: s.running,
            display_text,
            progress,
            preset_mins: (s.preset_secs / 60) as u32,
            lap_text: s.lap_text.clone(),
            finished: s.finished,
        }
    }

    pub fn take_finished_alert(&self) -> Option<String> {
        let mut s = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        advance(&mut s);
        s.pending_alert.take()
    }

    pub fn is_running(&self) -> bool {
        let mut s = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        advance(&mut s);
        s.running
    }

    pub fn set_mode(&self, stopwatch: bool) {
        let mut s = self.inner.lock().unwrap();
        advance(&mut s);
        let next = if stopwatch {
            TimerMode::Stopwatch
        } else {
            TimerMode::Countdown
        };
        if s.mode != next {
            s.mode = next;
            s.running = false;
            s.last_anchor = None;
            s.finished = false;
        }
    }

    pub fn set_preset_mins(&self, mins: u32) {
        let mut s = self.inner.lock().unwrap();
        let secs = (mins.clamp(1, 180) as u64) * 60;
        s.mode = TimerMode::Countdown;
        s.preset_secs = secs;
        s.remaining_ms = secs * 1000;
        s.running = true;
        s.last_anchor = Some(Instant::now());
        s.finished = false;
        s.pending_alert = None;
    }

    pub fn add_minute(&self) {
        let mut s = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        advance(&mut s);
        if s.mode == TimerMode::Countdown {
            let max_secs = 180 * 60;
            s.preset_secs = (s.preset_secs + 60).min(max_secs);
            s.remaining_ms = (s.remaining_ms + 60_000).min(max_secs * 1000);
            s.finished = false;
        }
    }

    pub fn toggle_run(&self) {
        let mut s = self.inner.lock().unwrap();
        advance(&mut s);
        if s.running {
            s.running = false;
            s.last_anchor = None;
        } else {
            if s.mode == TimerMode::Countdown && s.remaining_ms == 0 {
                s.remaining_ms = s.preset_secs * 1000;
            }
            s.running = true;
            s.finished = false;
            s.last_anchor = Some(Instant::now());
        }
    }

    pub fn reset(&self) {
        let mut s = self.inner.lock().unwrap();
        s.running = false;
        s.last_anchor = None;
        s.finished = false;
        s.pending_alert = None;
        match s.mode {
            TimerMode::Countdown => {
                s.remaining_ms = s.preset_secs * 1000;
            }
            TimerMode::Stopwatch => {
                s.elapsed_ms = 0;
                s.lap_text.clear();
            }
        }
    }

    pub fn lap(&self) {
        let mut s = self.inner.lock().unwrap();
        advance(&mut s);
        if s.mode == TimerMode::Stopwatch {
            s.lap_text = format!("Tur: {}", format_hms(s.elapsed_ms / 1000));
        }
    }
}

fn advance(s: &mut TimerInner) {
    if !s.running {
        return;
    }
    let now = Instant::now();
    if let Some(prev) = s.last_anchor {
        let delta_ms = now.duration_since(prev).as_millis() as u64;
        if delta_ms > 0 {
            // Advance anchor by exact consumed milliseconds so sub-ms remainders never drift
            s.last_anchor = Some(prev + std::time::Duration::from_millis(delta_ms));
            match s.mode {
                TimerMode::Countdown => {
                    if delta_ms >= s.remaining_ms {
                        s.remaining_ms = 0;
                        s.running = false;
                        s.last_anchor = None;
                        s.finished = true;
                        s.pending_alert = Some(format!(
                            "{} dakikalık zamanlayıcı tamamlandı.",
                            (s.preset_secs / 60).max(1)
                        ));
                    } else {
                        s.remaining_ms -= delta_ms;
                    }
                }
                TimerMode::Stopwatch => {
                    s.elapsed_ms = s.elapsed_ms.saturating_add(delta_ms);
                }
            }
        }
    } else {
        s.last_anchor = Some(now);
    }
}

pub fn format_hms(total_secs: u64) -> String {
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    if h > 0 {
        format!("{:02}:{:02}:{:02}", h, m, s)
    } else {
        format!("{:02}:{:02}", m, s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_preset_and_formatting() {
        assert_eq!(format_hms(0), "00:00");
        assert_eq!(format_hms(905), "15:05");
        assert_eq!(format_hms(3661), "01:01:01");

        let t = TimerHandle::new();
        t.set_preset_mins(5);
        let snap = t.snapshot();
        assert!(snap.running);
        assert_eq!(snap.preset_mins, 5);
        assert!(snap.display_text == "05:00" || snap.display_text == "04:59");
        t.reset();
        let snap2 = t.snapshot();
        assert!(!snap2.running);
        assert_eq!(snap2.display_text, "05:00");
    }
}

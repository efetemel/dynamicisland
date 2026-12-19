use chrono::{Local, TimeZone};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const LOCAL_NOTIF_BASE: u32 = 0xF000_0000;
static LOCAL_NOTIF_SEQ: AtomicU32 = AtomicU32::new(1);
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

#[derive(Debug, Clone)]
pub struct NotificationItem {
    pub id: u32,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub time_label: String,
    pub created_unix: i64,
}

#[derive(Debug, Clone, Default)]
pub struct NotificationsSnapshot {
    pub items: Vec<NotificationItem>,
    pub restricted: bool,
    pub latest_peek: Option<NotificationItem>,
    pub latest_peek_seq: u64,
}

impl NotificationsSnapshot {
    pub fn push_local_notification(
        &mut self,
        app_name: impl Into<String>,
        title: impl Into<String>,
        body: impl Into<String>,
    ) {
        let now = Local::now();
        let id = LOCAL_NOTIF_BASE.wrapping_add(LOCAL_NOTIF_SEQ.fetch_add(1, Ordering::Relaxed));
        let item = NotificationItem {
            id,
            app_name: app_name.into(),
            title: title.into(),
            body: body.into(),
            time_label: now.format("%H:%M").to_string(),
            created_unix: now.timestamp(),
        };
        // Avoid stacking duplicate local alerts for the same device/title
        self.items
            .retain(|existing| !(existing.id >= LOCAL_NOTIF_BASE && existing.app_name == item.app_name && existing.title == item.title));
        self.items.insert(0, item.clone());
        self.latest_peek = Some(item);
        self.latest_peek_seq = self.latest_peek_seq.wrapping_add(1);
    }
}

#[derive(Debug, Clone)]
pub enum NotificationCommand {
    Dismiss(u32),
    ClearAll,
}

pub fn spawn_notification_worker(
    state: Arc<Mutex<NotificationsSnapshot>>,
    notify_redraw: Arc<dyn Fn() + Send + Sync>,
) -> Sender<NotificationCommand> {
    let (tx, rx) = mpsc::channel::<NotificationCommand>();
    std::thread::Builder::new()
        .name("notif-worker".into())
        .spawn(move || {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            run_notification_loop(rx, state, notify_redraw);
        })
        .ok();
    tx
}

fn run_notification_loop(
    rx: Receiver<NotificationCommand>,
    state: Arc<Mutex<NotificationsSnapshot>>,
    notify_redraw: Arc<dyn Fn() + Send + Sync>,
) {
    let Ok(listener) = UserNotificationListener::Current() else {
        let mut s = state.lock().unwrap();
        s.restricted = true;
        notify_redraw();
        return;
    };

    let status = listener
        .RequestAccessAsync()
        .and_then(|op| op.get())
        .unwrap_or(UserNotificationListenerAccessStatus::Denied);

    if status != UserNotificationListenerAccessStatus::Allowed {
        let mut s = state.lock().unwrap();
        s.restricted = true;
        notify_redraw();
        return;
    }

    let mut seen_ids: HashSet<u32> = HashSet::new();
    let mut dismissed_ids: HashSet<u32> = HashSet::new();
    let mut active_win_ids: Vec<u32> = Vec::new();
    let mut first_pass = true;

    let apply_cmd = |cmd: NotificationCommand,
                     dismissed: &mut HashSet<u32>,
                     active_ids: &Vec<u32>| {
        match cmd {
            NotificationCommand::Dismiss(id) => {
                dismissed.insert(id);
                let _ = listener.RemoveNotification(id);
            }
            NotificationCommand::ClearAll => {
                for &id in active_ids {
                    dismissed.insert(id);
                    let _ = listener.RemoveNotification(id);
                }
                let _ = listener.ClearNotifications();
            }
        }
    };

    loop {
        while let Ok(cmd) = rx.try_recv() {
            apply_cmd(cmd, &mut dismissed_ids, &active_win_ids);
        }

        if let Ok(list) = listener
            .GetNotificationsAsync(NotificationKinds::Toast)
            .and_then(|op| op.get())
        {
            let mut parsed = Vec::new();
            let mut live_ids: HashSet<u32> = HashSet::new();
            let count = list.Size().unwrap_or(0);
            for i in 0..count {
                if let Ok(n) = list.GetAt(i) {
                    let id = n.Id().unwrap_or(0);
                    live_ids.insert(id);
                    if dismissed_ids.contains(&id) {
                        continue;
                    }
                    let app_name = n
                        .AppInfo()
                        .and_then(|a| a.DisplayInfo())
                        .and_then(|d| d.DisplayName())
                        .map(|s| s.to_string_lossy())
                        .unwrap_or_else(|_| "Windows".to_string());

                    let (title, body) = extract_toast_text(&n);
                    if !title.is_empty() || !body.is_empty() {
                        let (created_unix, time_label) = n
                            .CreationTime()
                            .ok()
                            .map(|dt| winrt_ticks_to_local(dt.UniversalTime))
                            .unwrap_or_else(|| {
                                let now = Local::now();
                                (now.timestamp(), now.format("%H:%M").to_string())
                            });

                        parsed.push(NotificationItem {
                            id,
                            app_name,
                            title,
                            body,
                            time_label,
                            created_unix,
                        });
                    }
                }
            }

            // Prune dismissed IDs that Windows has already removed; bound seen_ids to prevent unbounded growth
            dismissed_ids.retain(|id| live_ids.contains(id));
            if seen_ids.len() > 256 {
                seen_ids.retain(|id| live_ids.contains(id));
            }
            active_win_ids = live_ids.into_iter().collect();

            // Newest notifications first
            parsed.sort_by(|a, b| b.created_unix.cmp(&a.created_unix).then_with(|| b.id.cmp(&a.id)));

            let mut newly_arrived: Option<NotificationItem> = None;
            for item in &parsed {
                if !seen_ids.contains(&item.id) {
                    seen_ids.insert(item.id);
                    if !first_pass && newly_arrived.is_none() {
                        newly_arrived = Some(item.clone());
                    }
                }
            }
            first_pass = false;

            let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
            let local_items: Vec<NotificationItem> = guard
                .items
                .iter()
                .filter(|i| i.id >= LOCAL_NOTIF_BASE)
                .cloned()
                .collect();
            let mut merged = parsed;
            merged.extend(local_items);
            merged.sort_by(|a, b| b.created_unix.cmp(&a.created_unix).then_with(|| b.id.cmp(&a.id)));

            let changed = guard.items.len() != merged.len()
                || guard.items.first().map(|i| i.id) != merged.first().map(|i| i.id);
            guard.items = merged;
            if let Some(peek) = newly_arrived {
                guard.latest_peek = Some(peek);
                guard.latest_peek_seq = guard.latest_peek_seq.wrapping_add(1);
                drop(guard);
                notify_redraw();
            } else if changed {
                drop(guard);
                notify_redraw();
            }
        }

        // Wake immediately on dismiss/clear command or poll every 1.2s
        if let Ok(cmd) = rx.recv_timeout(Duration::from_millis(1200)) {
            apply_cmd(cmd, &mut dismissed_ids, &active_win_ids);
        }
    }
}

/// Converts WinRT DateTime.UniversalTime (100ns ticks since 1601-01-01 UTC) to local HH:MM.
fn winrt_ticks_to_local(ticks: i64) -> (i64, String) {
    const WINDOWS_TO_UNIX_EPOCH_SECS: i64 = 11_644_473_600;
    let unix_secs = (ticks / 10_000_000) - WINDOWS_TO_UNIX_EPOCH_SECS;
    if let Some(dt) = Local.timestamp_opt(unix_secs, 0).single() {
        (unix_secs, dt.format("%H:%M").to_string())
    } else {
        let now = Local::now();
        (now.timestamp(), now.format("%H:%M").to_string())
    }
}

/// Extracts ALL text lines from a Toast notification (Discord/WhatsApp sender, channel, message body).
fn extract_toast_text(n: &windows::UI::Notifications::UserNotification) -> (String, String) {
    let Ok(notif) = n.Notification() else {
        return (String::new(), String::new());
    };
    let Ok(visual) = notif.Visual() else {
        return (String::new(), String::new());
    };
    let Ok(template) = KnownNotificationBindings::ToastGeneric() else {
        return (String::new(), String::new());
    };
    let Ok(binding) = visual.GetBinding(&template) else {
        return (String::new(), String::new());
    };
    let Ok(texts) = binding.GetTextElements() else {
        return (String::new(), String::new());
    };

    let count = texts.Size().unwrap_or(0);
    let mut lines = Vec::new();
    for i in 0..count {
        if let Ok(elem) = texts.GetAt(i) {
            if let Ok(txt) = elem.Text() {
                let s = txt.to_string_lossy().trim().to_string();
                if !s.is_empty() {
                    lines.push(s);
                }
            }
        }
    }

    match lines.len() {
        0 => (String::new(), String::new()),
        1 => (lines.remove(0), String::new()),
        _ => {
            let title = lines.remove(0);
            let body = lines.join("  —  ");
            (title, body)
        }
    }
}

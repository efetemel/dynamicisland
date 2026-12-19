pub mod audio;
pub mod calendar;
pub mod clipboard;
pub mod colorpicker;
pub mod fixtures;
pub mod lyrics;
pub mod markets;
pub mod media;
pub mod notifications;
pub mod peripherals;
pub mod ping;
pub mod quick_controls;
pub mod screenshot;
pub mod steam;
pub mod system;
pub mod timer;
pub mod translate;
pub mod updater;
pub mod weather;

use crate::config::AppConfig;
use lyrics::{LyricsRequest, LyricsSnapshot};
use media::{MediaCommand, MediaFilterConfig, MediaSnapshot};
use notifications::{NotificationCommand, NotificationsSnapshot};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use system::SystemMonitor;
use weather::{WeatherSnapshot, WeatherTarget};

pub struct Providers {
    pub system: SystemMonitor,
    pub media: Arc<Mutex<MediaSnapshot>>,
    pub media_tx: Sender<MediaCommand>,
    pub media_filter: Arc<Mutex<MediaFilterConfig>>,
    pub lyrics: Arc<Mutex<LyricsSnapshot>>,
    pub lyrics_tx: Sender<LyricsRequest>,
    pub weather: Arc<Mutex<WeatherSnapshot>>,
    pub weather_target: Arc<Mutex<WeatherTarget>>,
    pub notifications: Arc<Mutex<NotificationsSnapshot>>,
    pub notif_tx: Sender<NotificationCommand>,
}

impl Providers {
    pub fn start(cfg: &AppConfig, notify_redraw: Arc<dyn Fn() + Send + Sync>) -> Self {
        let system = SystemMonitor::new();

        let media = Arc::new(Mutex::new(MediaSnapshot::default()));
        let media_filter = Arc::new(Mutex::new(MediaFilterConfig {
            filter_social: cfg.media_filter_social,
            ignore_browsers: cfg.media_ignore_browsers,
        }));
        let media_tx = media::spawn_media_worker(
            media.clone(),
            media_filter.clone(),
            notify_redraw.clone(),
        );

        let lyrics = Arc::new(Mutex::new(LyricsSnapshot::default()));
        let lyrics_tx = lyrics::spawn_lyrics_worker(lyrics.clone(), notify_redraw.clone());

        let weather = Arc::new(Mutex::new(WeatherSnapshot {
            city: cfg.weather_city.clone(),
            ..Default::default()
        }));
        let weather_target = Arc::new(Mutex::new(WeatherTarget {
            city: cfg.weather_city.clone(),
            lat: cfg.weather_lat,
            lon: cfg.weather_lon,
            dirty: false,
        }));
        weather::spawn_weather_worker(
            weather_target.clone(),
            weather.clone(),
            notify_redraw.clone(),
        );

        let notifications = Arc::new(Mutex::new(NotificationsSnapshot::default()));
        let notif_tx = notifications::spawn_notification_worker(notifications.clone(), notify_redraw);

        Self {
            system,
            media,
            media_tx,
            media_filter,
            lyrics,
            lyrics_tx,
            weather,
            weather_target,
            notifications,
            notif_tx,
        }
    }

    pub fn update_media_filter(&self, filter_social: bool, ignore_browsers: bool) {
        let mut f = self.media_filter.lock().unwrap();
        f.filter_social = filter_social;
        f.ignore_browsers = ignore_browsers;
    }

    pub fn update_weather_city(&self, city: &str) {
        let mut t = self.weather_target.lock().unwrap();
        if t.city != city {
            t.city = city.to_string();
            t.dirty = true;
        }
    }

    pub fn dismiss_notification(&self, id: u32) {
        let mut n = self.notifications.lock().unwrap();
        n.items.retain(|item| item.id != id);
        if n.latest_peek.as_ref().map(|p| p.id) == Some(id) {
            n.latest_peek = None;
        }
        drop(n);
        let _ = self.notif_tx.send(NotificationCommand::Dismiss(id));
    }

    pub fn clear_notifications(&self) {
        let mut n = self.notifications.lock().unwrap();
        n.items.clear();
        n.latest_peek = None;
        drop(n);
        let _ = self.notif_tx.send(NotificationCommand::ClearAll);
    }
}

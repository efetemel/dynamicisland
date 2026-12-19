pub mod i18n;
pub mod theme;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use theme::{ColorMode, CustomColors, ThemePalette, ThemePreset};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum IslandTab {
    Overview,
    Media,
    Calendar,
    System,
    Weather,
    Notifications,
    Screenshot,
    Plugins,
    ControlCenter,
}

impl IslandTab {
    pub const ALL: [IslandTab; 7] = [
        IslandTab::Overview,
        IslandTab::Media,
        IslandTab::Calendar,
        IslandTab::System,
        IslandTab::Weather,
        IslandTab::Notifications,
        IslandTab::Plugins,
    ];

    pub fn i18n_key(&self) -> &'static str {
        match self {
            IslandTab::Overview => "tab_overview",
            IslandTab::Media => "tab_media",
            IslandTab::Calendar => "tab_calendar",
            IslandTab::System => "tab_system",
            IslandTab::Weather => "tab_weather",
            IslandTab::Notifications => "tab_notifications",
            IslandTab::Screenshot => "tab_screenshot",
            IslandTab::Plugins => "tab_plugins",
            IslandTab::ControlCenter => "tab_control_center",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GreetingMode {
    Simple,      // "Merhaba Efe"
    TimeOfDay,   // "Günaydın Efe" / "İyi akşamlar Efe"
    CustomOnly,  // Custom greeting text
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimationProfile {
    Spring,
    Smooth,
    Snappy,
    Minimal,
}

impl AnimationProfile {
    pub const ALL: [AnimationProfile; 4] = [
        AnimationProfile::Spring,
        AnimationProfile::Smooth,
        AnimationProfile::Snappy,
        AnimationProfile::Minimal,
    ];

    pub fn i18n_key(&self) -> &'static str {
        match self {
            AnimationProfile::Spring => "anim_spring",
            AnimationProfile::Smooth => "anim_smooth",
            AnimationProfile::Snappy => "anim_snappy",
            AnimationProfile::Minimal => "anim_minimal",
        }
    }

    pub fn spring_params(&self) -> (f32, f32) {
        // (stiffness, damping)
        match self {
            AnimationProfile::Spring => (290.0, 24.0),
            AnimationProfile::Smooth => (220.0, 29.0),
            AnimationProfile::Snappy => (460.0, 36.0),
            AnimationProfile::Minimal => (1400.0, 74.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TabTransition {
    Slide,
    Fade,
    Scale,
}

impl TabTransition {
    pub const ALL: [TabTransition; 3] = [
        TabTransition::Slide,
        TabTransition::Fade,
        TabTransition::Scale,
    ];

    pub fn i18n_key(&self) -> &'static str {
        match self {
            TabTransition::Slide => "trans_slide",
            TabTransition::Fade => "trans_fade",
            TabTransition::Scale => "trans_scale",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisplayMode {
    AlwaysPill,
    AutoHide,
    TeardropNotch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TempUnit {
    Celsius,
    Fahrenheit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    // General
    pub user_name: String,
    pub custom_greeting: String,
    pub greeting_mode: GreetingMode,
    pub language: String,
    pub autostart: bool,
    pub auto_check_updates: bool,

    // Appearance & Theme
    pub theme_preset: ThemePreset,
    pub color_mode: ColorMode,
    pub custom_colors: CustomColors,
    pub opacity: f32,
    pub pill_corner_radius: f32,
    pub panel_corner_radius: f32,
    pub border_width: f32,
    pub pill_width: f32,
    pub pill_height: f32,
    pub panel_width: f32,
    pub panel_height: f32,

    // Animations
    pub animation_profile: AnimationProfile,
    pub tab_transition: TabTransition,
    pub animation_speed: f32,
    pub smooth_metrics: bool,

    // Position & Behavior
    pub display_mode: DisplayMode,
    pub monitor_index: usize,
    pub top_offset: f32,
    pub horizontal_offset: f32,
    pub hover_trigger_width: f32,
    pub hover_open_delay_ms: u32,
    pub hover_close_delay_ms: u32,
    pub hide_in_fullscreen: bool,
    pub hide_when_maximized: bool,
    pub show_seconds: bool,
    pub show_system_in_pill: bool,
    pub smart_default_tab: bool,
    pub notif_peek_duration_secs: u32,
    pub media_filter_social: bool,
    pub media_ignore_browsers: bool,

    // Modules & Menus
    pub enabled_tabs: Vec<IslandTab>,

    // Weather
    pub weather_city: String,
    pub weather_lat: f64,
    pub weather_lon: f64,
    pub temp_unit: TempUnit,

    // Plugins
    pub disabled_plugins: Vec<String>,
    pub plugin_order: Vec<String>,
    pub peripherals_enabled: bool,
    pub peripherals_mouse: bool,
    pub peripherals_headset: bool,
    pub peripherals_keyboard: bool,

    // Screenshot
    pub screenshot_auto_copy: bool,
    pub screenshot_delay_secs: u32,
    pub config_version: u32,
}

fn default_system_user_name() -> String {
    let raw = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "User".to_string();
    }
    let mut chars = trimmed.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => "User".to_string(),
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            user_name: default_system_user_name(),
            custom_greeting: String::new(),
            greeting_mode: GreetingMode::Simple,
            language: "tr".to_string(),
            autostart: false,
            auto_check_updates: true,

            theme_preset: ThemePreset::Obsidian,
            color_mode: ColorMode::Dark,
            custom_colors: CustomColors::default(),
            opacity: 0.95,
            pill_corner_radius: 19.0,
            panel_corner_radius: 26.0,
            border_width: 1.0,
            pill_width: 268.0,
            pill_height: 38.0,
            panel_width: 560.0,
            panel_height: 296.0,

            animation_profile: AnimationProfile::Spring,
            tab_transition: TabTransition::Slide,
            animation_speed: 1.0,
            smooth_metrics: true,

            display_mode: DisplayMode::AlwaysPill,
            monitor_index: 0,
            top_offset: 10.0,
            horizontal_offset: 0.0,
            hover_trigger_width: 300.0,
            hover_open_delay_ms: 90,
            hover_close_delay_ms: 320,
            hide_in_fullscreen: true,
            hide_when_maximized: true,
            show_seconds: false,
            show_system_in_pill: false,
            smart_default_tab: true,
            notif_peek_duration_secs: 4,
            media_filter_social: true,
            media_ignore_browsers: false,

            enabled_tabs: IslandTab::ALL.to_vec(),

            weather_city: "Istanbul".to_string(),
            weather_lat: 41.0082,
            weather_lon: 28.9784,
            temp_unit: TempUnit::Celsius,

            disabled_plugins: Vec::new(),
            plugin_order: Vec::new(),
            peripherals_enabled: true,
            peripherals_mouse: true,
            peripherals_headset: true,
            peripherals_keyboard: true,

            screenshot_auto_copy: true,
            screenshot_delay_secs: 0,
            config_version: 3,
        }
    }
}

fn sanitize_f32(val: f32, default: f32, min: f32, max: f32) -> f32 {
    if val.is_finite() {
        val.clamp(min, max)
    } else {
        default
    }
}

fn sanitize_f64(val: f64, default: f64, min: f64, max: f64) -> f64 {
    if val.is_finite() {
        val.clamp(min, max)
    } else {
        default
    }
}

impl AppConfig {
    pub fn config_dir() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("DynamicIsland")
    }

    pub fn config_path() -> PathBuf {
        Self::config_dir().join("config.toml")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(mut cfg) = toml::from_str::<AppConfig>(&raw) {
                let mut seen = std::collections::HashSet::new();
                cfg.enabled_tabs
                    .retain(|t| *t != IslandTab::Screenshot && seen.insert(*t));
                if cfg.config_version < 3 {
                    cfg.config_version = 3;
                    let _ = cfg.save();
                }
                if cfg.enabled_tabs.is_empty() {
                    cfg.enabled_tabs = vec![IslandTab::Overview];
                }
                cfg.notif_peek_duration_secs = cfg.notif_peek_duration_secs.clamp(2, 12);
                cfg.sanitize();
                return cfg;
            }
        }
        let cfg = Self::default();
        let _ = cfg.save();
        cfg
    }

    pub fn sanitize(&mut self) {
        let def = Self::default();
        self.opacity = sanitize_f32(self.opacity, def.opacity, 0.35, 1.0);
        self.border_width = sanitize_f32(self.border_width, def.border_width, 0.0, 4.0);
        self.pill_width = sanitize_f32(self.pill_width, def.pill_width, 160.0, 420.0);
        self.pill_height = sanitize_f32(self.pill_height, def.pill_height, 26.0, 56.0);
        self.pill_corner_radius =
            sanitize_f32(self.pill_corner_radius, def.pill_corner_radius, 8.0, 28.0);
        self.panel_width = sanitize_f32(self.panel_width, def.panel_width, 400.0, 640.0);
        self.panel_height = sanitize_f32(self.panel_height, def.panel_height, 200.0, 360.0);
        self.panel_corner_radius =
            sanitize_f32(self.panel_corner_radius, def.panel_corner_radius, 12.0, 36.0);
        self.top_offset = sanitize_f32(self.top_offset, def.top_offset, 0.0, 40.0);
        self.horizontal_offset =
            sanitize_f32(self.horizontal_offset, def.horizontal_offset, -120.0, 120.0);
        self.hover_trigger_width =
            sanitize_f32(self.hover_trigger_width, def.hover_trigger_width, 80.0, 500.0);
        self.animation_speed = sanitize_f32(self.animation_speed, def.animation_speed, 0.4, 2.5);
        self.weather_lat = sanitize_f64(self.weather_lat, def.weather_lat, -90.0, 90.0);
        self.weather_lon = sanitize_f64(self.weather_lon, def.weather_lon, -180.0, 180.0);
    }

    pub fn save(&self) -> std::io::Result<()> {
        let dir = Self::config_dir();
        std::fs::create_dir_all(&dir)?;
        let raw = toml::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        std::fs::write(Self::config_path(), raw)
    }

    pub fn palette(&self) -> ThemePalette {
        ThemePalette::resolve(
            self.theme_preset,
            self.color_mode,
            self.opacity,
            &self.custom_colors,
        )
    }

    pub fn is_tab_enabled(&self, tab: IslandTab) -> bool {
        self.enabled_tabs.contains(&tab)
    }

    pub fn toggle_tab(&mut self, tab: IslandTab) {
        if let Some(pos) = self.enabled_tabs.iter().position(|t| *t == tab) {
            if self.enabled_tabs.len() > 1 {
                self.enabled_tabs.remove(pos);
            }
        } else {
            self.enabled_tabs.push(tab);
        }
    }

    pub fn move_tab(&mut self, tab: IslandTab, delta: isize) {
        if let Some(pos) = self.enabled_tabs.iter().position(|t| *t == tab) {
            let new_pos =
                (pos as isize + delta).clamp(0, self.enabled_tabs.len() as isize - 1) as usize;
            if new_pos != pos {
                let item = self.enabled_tabs.remove(pos);
                self.enabled_tabs.insert(new_pos, item);
            }
        }
    }

    pub fn ordered_tabs(&self) -> Vec<(IslandTab, bool)> {
        let mut out: Vec<(IslandTab, bool)> =
            self.enabled_tabs.iter().copied().map(|t| (t, true)).collect();
        for tab in IslandTab::ALL {
            if !self.enabled_tabs.contains(&tab) {
                out.push((tab, false));
            }
        }
        out
    }

    pub fn reset_tab_order(&mut self) {
        self.enabled_tabs = IslandTab::ALL.to_vec();
    }

    pub fn move_plugin(&mut self, id: &str, delta: isize, current_ids: &[String]) {
        for cid in current_ids {
            if !self.plugin_order.iter().any(|x| x == cid) {
                self.plugin_order.push(cid.clone());
            }
        }
        self.plugin_order
            .retain(|x| current_ids.iter().any(|cid| cid == x));

        if let Some(pos) = self.plugin_order.iter().position(|x| x == id) {
            let new_pos = (pos as isize + delta)
                .clamp(0, self.plugin_order.len() as isize - 1) as usize;
            if new_pos != pos {
                let item = self.plugin_order.remove(pos);
                self.plugin_order.insert(new_pos, item);
            }
        }
    }

    pub fn resolve_default_tab(&self, has_media: bool) -> IslandTab {
        if has_media && self.is_tab_enabled(IslandTab::Media) {
            return IslandTab::Media;
        }
        if self.theme_preset == ThemePreset::WinUI3 {
            return IslandTab::ControlCenter;
        }
        if self.is_tab_enabled(IslandTab::Overview) {
            return IslandTab::Overview;
        }
        self.enabled_tabs
            .first()
            .copied()
            .unwrap_or(IslandTab::Overview)
    }

    pub fn apply_autostart(&self) {
        use windows::core::w;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
            KEY_SET_VALUE, REG_SZ,
        };
        unsafe {
            let mut hkey = HKEY::default();
            let subkey = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_SET_VALUE, &mut hkey).is_ok() {
                let value_name = w!("DynamicIsland");
                if self.autostart {
                    if let Ok(exe) = std::env::current_exe() {
                        let wide: Vec<u16> = format!("\"{}\"", exe.display())
                            .encode_utf16()
                            .chain(std::iter::once(0))
                            .collect();
                        let bytes = std::slice::from_raw_parts(
                            wide.as_ptr() as *const u8,
                            wide.len() * 2,
                        );
                        let _ = RegSetValueExW(hkey, value_name, 0, REG_SZ, Some(bytes));
                    }
                } else {
                    let _ = RegDeleteValueW(hkey, value_name);
                }
                let _ = RegCloseKey(hkey);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_recovers_nan_and_infinite_floats() {
        let mut cfg = AppConfig::default();
        cfg.opacity = f32::NAN;
        cfg.panel_width = f32::INFINITY;
        cfg.animation_speed = f32::NEG_INFINITY;
        cfg.weather_lat = f64::NAN;
        cfg.sanitize();
        assert!(cfg.opacity.is_finite() && cfg.opacity >= 0.35);
        assert!(cfg.panel_width.is_finite() && cfg.panel_width >= 400.0);
        assert!(cfg.animation_speed.is_finite() && cfg.animation_speed >= 0.4);
        assert!(cfg.weather_lat.is_finite());
    }

    #[test]
    fn config_toml_roundtrip() {
        let cfg = AppConfig::default();
        let serialized = toml::to_string_pretty(&cfg).unwrap();
        let parsed: AppConfig = toml::from_str(&serialized).unwrap();
        assert!(!parsed.user_name.is_empty());
        assert_eq!(parsed.language, "tr");
        assert_eq!(parsed.enabled_tabs.len(), IslandTab::ALL.len());
        assert!(parsed.smart_default_tab);
    }

    #[test]
    fn tab_reorder_and_default_resolution() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.resolve_default_tab(true), IslandTab::Media);
        assert_eq!(cfg.resolve_default_tab(false), IslandTab::Overview);

        cfg.move_tab(IslandTab::Calendar, -1);
        assert_eq!(cfg.enabled_tabs[1], IslandTab::Calendar);
        assert_eq!(cfg.enabled_tabs[2], IslandTab::Media);

        cfg.toggle_tab(IslandTab::Weather);
        let ordered = cfg.ordered_tabs();
        assert_eq!(ordered.last().unwrap(), &(IslandTab::Weather, false));

        let ids = vec![
            "audio-mixer".to_string(),
            "battery-devices".to_string(),
            "match-fixtures".to_string(),
        ];
        cfg.move_plugin("match-fixtures", -1, &ids);
        assert_eq!(
            cfg.plugin_order,
            vec!["audio-mixer", "match-fixtures", "battery-devices"]
        );
        cfg.move_plugin("match-fixtures", -1, &ids);
        assert_eq!(
            cfg.plugin_order,
            vec!["match-fixtures", "audio-mixer", "battery-devices"]
        );
    }
}

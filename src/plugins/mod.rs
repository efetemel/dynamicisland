pub mod ui;

use crate::providers::audio::{AudioCommand, AudioHandle};
use crate::providers::clipboard::ClipboardHandle;
use crate::providers::colorpicker::ColorPickerHandle;
use crate::providers::fixtures::{FixturesHandle, MatchFixture};
use crate::providers::markets::MarketsHandle;
use crate::providers::peripherals::{DeviceBatteryState, PeripheralsHandle};
use crate::providers::ping::PingHandle;
use crate::providers::steam::SteamHandle;
use crate::providers::timer::{TimerHandle, TimerMode};
use crate::providers::translate::TranslateHandle;
use rhai::{Array, Dynamic, Engine, Map, Scope, AST};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ui::{parse_render_tree, PluginRenderTree};

const BUILTIN_PLUGINS: [(&str, &str, &str); 5] = [
    (
        "battery-devices",
        include_str!("../../plugins/battery-devices/manifest.json"),
        include_str!("../../plugins/battery-devices/main.rhai"),
    ),
    (
        "match-fixtures",
        include_str!("../../plugins/match-fixtures/manifest.json"),
        include_str!("../../plugins/match-fixtures/main.rhai"),
    ),
    (
        "market-ticker",
        include_str!("../../plugins/market-ticker/manifest.json"),
        include_str!("../../plugins/market-ticker/main.rhai"),
    ),
    (
        "steam-tracker",
        include_str!("../../plugins/steam-tracker/manifest.json"),
        include_str!("../../plugins/steam-tracker/main.rhai"),
    ),
    (
        "quick-translate",
        include_str!("../../plugins/quick-translate/manifest.json"),
        include_str!("../../plugins/quick-translate/main.rhai"),
    ),
];

/// Built-in utilities that now live natively inside the Control Center (⚙) rather than the Plugins dock.
const CONTROL_CENTER_NATIVE_IDS: [&str; 5] = [
    "audio-mixer",
    "clipboard-history",
    "net-ping",
    "quick-timer",
    "color-picker",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author: String,
    #[serde(default = "default_tick_ms")]
    pub tick_ms: u64,
}

fn default_tick_ms() -> u64 {
    1000
}

pub struct LoadedPlugin {
    pub manifest: PluginManifest,
    pub enabled: bool,
    pub tree: PluginRenderTree,
    pub last_error: Option<String>,
    ast: AST,
    state: Map,
    last_tick: Instant,
}

pub struct PluginManager {
    engine: Engine,
    pub plugins: Vec<LoadedPlugin>,
    pub active_index: usize,
    pub peripherals: PeripheralsHandle,
    pub fixtures: FixturesHandle,
    pub audio: AudioHandle,
    pub clipboard: ClipboardHandle,
    pub ping: PingHandle,
    pub markets: MarketsHandle,
    pub steam: SteamHandle,
    pub timer: TimerHandle,
    pub translate: TranslateHandle,
    pub colorpicker: ColorPickerHandle,
}

fn fixture_to_map(m: &MatchFixture) -> Dynamic {
    let mut map = Map::new();
    map.insert("league_id".into(), Dynamic::from(m.league_id.clone()));
    map.insert("league".into(), Dynamic::from(m.league_label.clone()));
    map.insert("home_name".into(), Dynamic::from(m.home_name.clone()));
    map.insert("home_abbr".into(), Dynamic::from(m.home_abbr.clone()));
    map.insert("home_color".into(), Dynamic::from(m.home_color.clone()));
    map.insert("home_logo".into(), Dynamic::from(m.home_logo.clone()));
    map.insert("home_score".into(), Dynamic::from(m.home_score.clone()));
    map.insert("away_name".into(), Dynamic::from(m.away_name.clone()));
    map.insert("away_abbr".into(), Dynamic::from(m.away_abbr.clone()));
    map.insert("away_color".into(), Dynamic::from(m.away_color.clone()));
    map.insert("away_logo".into(), Dynamic::from(m.away_logo.clone()));
    map.insert("away_score".into(), Dynamic::from(m.away_score.clone()));
    map.insert("time_label".into(), Dynamic::from(m.time_label.clone()));
    map.insert("state".into(), Dynamic::from(m.state.clone()));
    map.insert("status_detail".into(), Dynamic::from(m.status_detail.clone()));
    Dynamic::from(map)
}

fn device_to_map(d: &DeviceBatteryState) -> Dynamic {
    let mut m = Map::new();
    m.insert("kind".into(), Dynamic::from(d.kind.to_string()));
    m.insert("name".into(), Dynamic::from(d.name.to_string()));
    m.insert("status".into(), Dynamic::from(d.status.clone()));
    m.insert(
        "battery".into(),
        d.battery
            .map(|b| Dynamic::from(b as i64))
            .unwrap_or(Dynamic::from(-1i64)),
    );
    m.insert("charging".into(), Dynamic::from(d.charging));
    m.insert("connection".into(), Dynamic::from(d.connection.clone()));
    Dynamic::from(m)
}

impl PluginManager {
    pub fn new(
        peripherals: PeripheralsHandle,
        fixtures: FixturesHandle,
        audio: AudioHandle,
        clipboard: ClipboardHandle,
        ping: PingHandle,
        markets: MarketsHandle,
        steam: SteamHandle,
        timer: TimerHandle,
        translate: TranslateHandle,
        colorpicker: ColorPickerHandle,
    ) -> Self {
        let mut engine = Engine::new();
        engine.set_max_operations(50_000);
        engine.set_max_call_levels(16);
        engine.set_max_expr_depths(64, 64);
        engine.set_max_string_size(16 * 1024);

        // Helper functions exposed to plugins
        engine.register_fn("fmt_mmss", |total_secs: i64| -> String {
            let s = total_secs.max(0);
            format!("{:02}:{:02}", s / 60, s % 60)
        });

        let p_read = peripherals.clone();
        engine.register_fn("peripherals_status", move || -> Map {
            let snap = p_read.snapshot();
            let mut out = Map::new();
            out.insert("enabled".into(), Dynamic::from(snap.enabled));
            let mut devices: Array = Vec::new();
            if snap.mouse_enabled {
                devices.push(device_to_map(&snap.mouse));
            }
            if snap.headset_enabled {
                devices.push(device_to_map(&snap.headset));
            }
            if snap.keyboard_enabled {
                devices.push(device_to_map(&snap.keyboard));
            }
            out.insert("devices".into(), Dynamic::from(devices));
            out
        });

        let p_ref = peripherals.clone();
        engine.register_fn("peripherals_refresh", move || {
            p_ref.request_refresh();
        });

        let f_read = fixtures.clone();
        engine.register_fn("fixtures_status", move || -> Map {
            let snap = f_read.snapshot();
            let mut out = Map::new();
            out.insert("loading".into(), Dynamic::from(snap.loading));
            out.insert(
                "error".into(),
                Dynamic::from(snap.error.unwrap_or_default()),
            );
            let items: Array = snap.matches.iter().map(fixture_to_map).collect();
            out.insert("matches".into(), Dynamic::from(items));
            out
        });

        let f_ref = fixtures.clone();
        engine.register_fn("fixtures_refresh", move || {
            f_ref.request_refresh();
        });

        // Audio mixer host API
        let a_read = audio.clone();
        engine.register_fn("audio_status", move || -> Map {
            let snap = a_read.snapshot();
            let mut out = Map::new();
            out.insert("master_volume".into(), Dynamic::from(snap.master_volume as f64));
            out.insert("master_muted".into(), Dynamic::from(snap.master_muted));
            out.insert("mic_available".into(), Dynamic::from(snap.mic_available));
            out.insert("mic_muted".into(), Dynamic::from(snap.mic_muted));
            out.insert("mic_name".into(), Dynamic::from(snap.mic_name));
            let outs: Array = snap
                .outputs
                .iter()
                .map(|o| {
                    let mut m = Map::new();
                    m.insert("id".into(), Dynamic::from(o.id.clone()));
                    m.insert("name".into(), Dynamic::from(o.name.clone()));
                    m.insert("active".into(), Dynamic::from(o.active));
                    Dynamic::from(m)
                })
                .collect();
            out.insert("outputs".into(), Dynamic::from(outs));
            out
        });
        let a_cmd = audio.clone();
        engine.register_fn("audio_toggle_mic", move || {
            a_cmd.send(AudioCommand::ToggleMicMute);
        });
        let a_cmd2 = audio.clone();
        engine.register_fn("audio_toggle_master", move || {
            a_cmd2.send(AudioCommand::ToggleMasterMute);
        });
        let a_cmd3 = audio.clone();
        engine.register_fn("audio_step_volume", move |delta: f64| {
            a_cmd3.send(AudioCommand::StepMasterVolume(delta as f32));
        });
        let a_cmd4 = audio.clone();
        engine.register_fn("audio_set_output", move |id: String| {
            a_cmd4.send(AudioCommand::SetOutputDevice(id));
        });

        // Clipboard history host API
        let c_read = clipboard.clone();
        engine.register_fn("clipboard_status", move || -> Map {
            let snap = c_read.snapshot();
            let mut out = Map::new();
            out.insert(
                "copied_id".into(),
                Dynamic::from(snap.copied_id.map(|v| v as i64).unwrap_or(-1)),
            );
            let items: Array = snap
                .items
                .iter()
                .map(|e| {
                    let mut m = Map::new();
                    m.insert("id".into(), Dynamic::from(e.id as i64));
                    m.insert("preview".into(), Dynamic::from(e.preview.clone()));
                    m.insert("time_label".into(), Dynamic::from(e.time_label.clone()));
                    m.insert("pinned".into(), Dynamic::from(e.pinned));
                    Dynamic::from(m)
                })
                .collect();
            out.insert("items".into(), Dynamic::from(items));
            out
        });
        let c_copy = clipboard.clone();
        engine.register_fn("clipboard_copy", move |id: i64| {
            if id > 0 {
                c_copy.copy_entry(id as u64);
            }
        });
        let c_pin = clipboard.clone();
        engine.register_fn("clipboard_toggle_pin", move |id: i64| {
            if id > 0 {
                c_pin.toggle_pin(id as u64);
            }
        });
        let c_clr = clipboard.clone();
        engine.register_fn("clipboard_clear", move || {
            c_clr.clear_unpinned();
        });

        // Ping monitor host API
        let pg_read = ping.clone();
        engine.register_fn("ping_status", move || -> Map {
            let snap = pg_read.snapshot();
            let mut out = Map::new();
            out.insert("target_id".into(), Dynamic::from(snap.target_id));
            out.insert("target_label".into(), Dynamic::from(snap.target_label));
            out.insert("running".into(), Dynamic::from(snap.running));
            out.insert(
                "current_ms".into(),
                Dynamic::from(snap.current_ms.map(|v| v as i64).unwrap_or(-1)),
            );
            out.insert("avg_ms".into(), Dynamic::from(snap.avg_ms as i64));
            out.insert("jitter_ms".into(), Dynamic::from(snap.jitter_ms as i64));
            out.insert("loss_pct".into(), Dynamic::from(snap.loss_pct as f64));
            let hist: Array = snap
                .history
                .iter()
                .map(|v| Dynamic::from(*v as f64))
                .collect();
            out.insert("history".into(), Dynamic::from(hist));
            out
        });
        let pg_t = ping.clone();
        engine.register_fn("ping_set_target", move |id: String| {
            pg_t.set_target(&id);
        });
        let pg_r = ping.clone();
        engine.register_fn("ping_toggle", move || {
            pg_r.toggle_running();
        });

        // Markets host API
        let mk_read = markets.clone();
        engine.register_fn("markets_status", move || -> Map {
            let snap = mk_read.snapshot();
            let mut out = Map::new();
            out.insert("loading".into(), Dynamic::from(snap.loading));
            out.insert("error".into(), Dynamic::from(snap.error.unwrap_or_default()));
            let items: Array = snap
                .quotes
                .iter()
                .map(|q| {
                    let mut m = Map::new();
                    m.insert("id".into(), Dynamic::from(q.id.clone()));
                    m.insert("category".into(), Dynamic::from(q.category.clone()));
                    m.insert("symbol".into(), Dynamic::from(q.symbol.clone()));
                    m.insert("name".into(), Dynamic::from(q.name.clone()));
                    m.insert("price".into(), Dynamic::from(q.price_text.clone()));
                    m.insert("change_pct".into(), Dynamic::from(q.change_pct));
                    Dynamic::from(m)
                })
                .collect();
            out.insert("quotes".into(), Dynamic::from(items));
            out
        });
        let mk_ref = markets.clone();
        engine.register_fn("markets_refresh", move || {
            mk_ref.request_refresh();
        });

        // Steam tracker host API
        let st_read = steam.clone();
        engine.register_fn("steam_status", move || -> Map {
            let snap = st_read.snapshot();
            let mut out = Map::new();
            out.insert("installed".into(), Dynamic::from(snap.installed));
            let items: Array = snap
                .games
                .iter()
                .map(|g| {
                    let mut m = Map::new();
                    m.insert("appid".into(), Dynamic::from(g.appid.clone()));
                    m.insert("name".into(), Dynamic::from(g.name.clone()));
                    m.insert("downloading".into(), Dynamic::from(g.downloading));
                    m.insert("progress".into(), Dynamic::from(g.progress as f64));
                    m.insert("detail".into(), Dynamic::from(g.detail.clone()));
                    Dynamic::from(m)
                })
                .collect();
            out.insert("games".into(), Dynamic::from(items));
            out
        });

        // Timer & Stopwatch host API
        let tm_read = timer.clone();
        engine.register_fn("timer_status", move || -> Map {
            let snap = tm_read.snapshot();
            let mut out = Map::new();
            out.insert(
                "is_stopwatch".into(),
                Dynamic::from(snap.mode == TimerMode::Stopwatch),
            );
            out.insert("running".into(), Dynamic::from(snap.running));
            out.insert("display_text".into(), Dynamic::from(snap.display_text));
            out.insert("progress".into(), Dynamic::from(snap.progress as f64));
            out.insert("preset_mins".into(), Dynamic::from(snap.preset_mins as i64));
            out.insert("lap_text".into(), Dynamic::from(snap.lap_text));
            out.insert("finished".into(), Dynamic::from(snap.finished));
            out
        });
        let tm_m = timer.clone();
        engine.register_fn("timer_set_mode", move |sw: bool| tm_m.set_mode(sw));
        let tm_p = timer.clone();
        engine.register_fn("timer_preset", move |mins: i64| {
            tm_p.set_preset_mins(mins.max(1) as u32);
        });
        let tm_a = timer.clone();
        engine.register_fn("timer_add_min", move || tm_a.add_minute());
        let tm_t = timer.clone();
        engine.register_fn("timer_toggle", move || tm_t.toggle_run());
        let tm_r = timer.clone();
        engine.register_fn("timer_reset", move || tm_r.reset());
        let tm_l = timer.clone();
        engine.register_fn("timer_lap", move || tm_l.lap());

        // Translate host API
        let tr_read = translate.clone();
        engine.register_fn("translate_status", move || -> Map {
            let snap = tr_read.snapshot();
            let mut out = Map::new();
            out.insert("direction".into(), Dynamic::from(snap.direction));
            out.insert("source_text".into(), Dynamic::from(snap.source_text));
            out.insert("translated_text".into(), Dynamic::from(snap.translated_text));
            out.insert("detected_lang".into(), Dynamic::from(snap.detected_lang));
            out.insert("loading".into(), Dynamic::from(snap.loading));
            out.insert("copied_flash".into(), Dynamic::from(snap.copied_flash));
            out.insert("error".into(), Dynamic::from(snap.error));
            out
        });
        let tr_d = translate.clone();
        engine.register_fn("translate_toggle_dir", move || tr_d.toggle_direction());
        let tr_c = translate.clone();
        engine.register_fn("translate_copy", move || tr_c.copy_translation());

        // Color picker host API
        let cp_read = colorpicker.clone();
        engine.register_fn("colorpicker_status", move || -> Map {
            let snap = cp_read.snapshot();
            let mut out = Map::new();
            out.insert("has_color".into(), Dynamic::from(snap.current.is_some()));
            out.insert(
                "hex".into(),
                Dynamic::from(snap.current.as_ref().map(|c| c.hex.clone()).unwrap_or_default()),
            );
            out.insert(
                "rgb_css".into(),
                Dynamic::from(
                    snap.current
                        .as_ref()
                        .map(|c| c.rgb_css.clone())
                        .unwrap_or_default(),
                ),
            );
            out.insert("copied_label".into(), Dynamic::from(snap.copied_label));
            let hist: Array = snap
                .history
                .iter()
                .map(|c| Dynamic::from(c.hex.clone()))
                .collect();
            out.insert("history".into(), Dynamic::from(hist));
            out
        });
        let cp_h = colorpicker.clone();
        engine.register_fn("colorpicker_copy_hex", move || cp_h.copy_hex());
        let cp_r = colorpicker.clone();
        engine.register_fn("colorpicker_copy_rgb", move || cp_r.copy_rgb());
        let cp_s = colorpicker.clone();
        engine.register_fn("colorpicker_select", move |idx: i64| {
            if idx >= 0 {
                cp_s.select_history(idx as usize);
            }
        });

        Self {
            engine,
            plugins: Vec::new(),
            active_index: 0,
            peripherals,
            fixtures,
            audio,
            clipboard,
            ping,
            markets,
            steam,
            timer,
            translate,
            colorpicker,
        }
    }

    pub fn plugins_dirs() -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(p) = exe.parent() {
                dirs.push(p.join("plugins"));
            }
        }
        dirs.push(PathBuf::from("plugins"));
        dirs.push(crate::config::AppConfig::config_dir().join("plugins"));
        dirs
    }

    pub fn primary_plugins_dir() -> PathBuf {
        let app_dir = crate::config::AppConfig::config_dir().join("plugins");
        let local = PathBuf::from("plugins");
        if local.exists() {
            local
        } else {
            let _ = std::fs::create_dir_all(&app_dir);
            app_dir
        }
    }

    pub fn ensure_builtin_plugins() {
        let base = crate::config::AppConfig::config_dir().join("plugins");
        if std::fs::create_dir_all(&base).is_err() {
            return;
        }
        for (id, manifest, script) in BUILTIN_PLUGINS {
            let dir = base.join(id);
            let manifest_path = dir.join("manifest.json");
            let script_path = dir.join("main.rhai");
            if !manifest_path.exists() || !script_path.exists() {
                if std::fs::create_dir_all(&dir).is_ok() {
                    if !manifest_path.exists() {
                        let _ = std::fs::write(&manifest_path, manifest);
                    }
                    if !script_path.exists() {
                        let _ = std::fs::write(&script_path, script);
                    }
                }
            }
        }
    }

    pub fn reload(&mut self, disabled_ids: &[String], order: &[String]) {
        Self::ensure_builtin_plugins();
        let prev_active_id = self
            .plugins
            .get(self.active_index)
            .map(|p| p.manifest.id.clone());
        self.plugins.clear();
        let mut seen_ids = HashSet::new();

        for dir in Self::plugins_dirs() {
            if !dir.is_dir() {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                if let Some(plugin) = self.load_from_dir(&path, disabled_ids) {
                    if CONTROL_CENTER_NATIVE_IDS.contains(&plugin.manifest.id.as_str()) {
                        continue;
                    }
                    if seen_ids.insert(plugin.manifest.id.clone()) {
                        self.plugins.push(plugin);
                    }
                }
            }
        }

        self.plugins.sort_by(|a, b| {
            let pos_a = order
                .iter()
                .position(|id| id == &a.manifest.id)
                .unwrap_or(usize::MAX);
            let pos_b = order
                .iter()
                .position(|id| id == &b.manifest.id)
                .unwrap_or(usize::MAX);
            pos_a
                .cmp(&pos_b)
                .then_with(|| a.manifest.name.cmp(&b.manifest.name))
        });

        if let Some(prev_id) = prev_active_id {
            if let Some(new_idx) = self.plugins.iter().position(|p| p.manifest.id == prev_id) {
                self.active_index = new_idx;
            }
        }
        if self.active_index >= self.plugins.len() {
            self.active_index = 0;
        }
    }

    fn load_from_dir(&self, dir: &Path, disabled_ids: &[String]) -> Option<LoadedPlugin> {
        let manifest_raw = std::fs::read_to_string(dir.join("manifest.json")).ok()?;
        let manifest: PluginManifest = serde_json::from_str(&manifest_raw).ok()?;
        let script_raw = std::fs::read_to_string(dir.join("main.rhai")).ok()?;
        let ast = self.engine.compile(&script_raw).ok()?;

        let enabled = !disabled_ids.contains(&manifest.id);
        let mut state = Map::new();
        let mut scope = Scope::new();
        let mut last_error = None;

        match self
            .engine
            .call_fn::<Dynamic>(&mut scope, &ast, "init", (state.clone(),))
        {
            Ok(val) => {
                if let Some(m) = val.try_cast::<Map>() {
                    state = m;
                }
            }
            Err(e) => {
                last_error = Some(e.to_string());
            }
        }

        let tree = if enabled {
            self.eval_render(&ast, &state)
        } else {
            PluginRenderTree::default()
        };

        Some(LoadedPlugin {
            manifest,
            enabled,
            tree,
            last_error,
            ast,
            state,
            last_tick: Instant::now(),
        })
    }

    fn eval_render(&self, ast: &AST, state: &Map) -> PluginRenderTree {
        let mut scope = Scope::new();
        match self
            .engine
            .call_fn::<Dynamic>(&mut scope, ast, "render", (state.clone(),))
        {
            Ok(val) => parse_render_tree(val),
            Err(_) => PluginRenderTree::default(),
        }
    }

    pub fn active_plugin_id(&self) -> Option<&str> {
        self.plugins
            .get(self.active_index)
            .filter(|p| p.enabled)
            .or_else(|| self.plugins.iter().find(|p| p.enabled))
            .map(|p| p.manifest.id.as_str())
    }

    pub fn tick(&mut self) -> bool {
        let target_idx = self
            .plugins
            .get(self.active_index)
            .filter(|p| p.enabled)
            .map(|_| self.active_index)
            .or_else(|| self.plugins.iter().position(|p| p.enabled));
        let Some(i) = target_idx else {
            return false;
        };

        let now = Instant::now();
        let interval = Duration::from_millis(self.plugins[i].manifest.tick_ms.max(250));
        if now.duration_since(self.plugins[i].last_tick) < interval {
            return false;
        }
        self.plugins[i].last_tick = now;
        let mut scope = Scope::new();
        let res = self.engine.call_fn::<Dynamic>(
            &mut scope,
            &self.plugins[i].ast,
            "tick",
            (self.plugins[i].state.clone(),),
        );
        match res {
            Ok(val) => {
                if let Some(m) = val.try_cast::<Map>() {
                    self.plugins[i].state = m;
                    let next_tree =
                        self.eval_render(&self.plugins[i].ast, &self.plugins[i].state);
                    let changed = format!("{:?}", next_tree) != format!("{:?}", self.plugins[i].tree);
                    self.plugins[i].tree = next_tree;
                    self.plugins[i].last_error = None;
                    return changed;
                }
            }
            Err(e) => {
                self.plugins[i].last_error = Some(e.to_string());
                return true;
            }
        }
        false
    }

    pub fn dispatch_action(&mut self, plugin_id: &str, action_id: &str) -> bool {
        let Some(idx) = self
            .plugins
            .iter()
            .position(|p| p.manifest.id == plugin_id && p.enabled)
        else {
            return false;
        };
        let mut scope = Scope::new();
        let res = self.engine.call_fn::<Dynamic>(
            &mut scope,
            &self.plugins[idx].ast,
            "on_action",
            (self.plugins[idx].state.clone(), action_id.to_string()),
        );
        match res {
            Ok(val) => {
                if let Some(m) = val.try_cast::<Map>() {
                    self.plugins[idx].state = m;
                }
                self.plugins[idx].tree =
                    self.eval_render(&self.plugins[idx].ast, &self.plugins[idx].state);
                self.plugins[idx].last_error = None;
                true
            }
            Err(e) => {
                self.plugins[idx].last_error = Some(e.to_string());
                true
            }
        }
    }

    pub fn force_tick_plugin(&mut self, plugin_id: &str) {
        if let Some(idx) = self
            .plugins
            .iter()
            .position(|p| p.manifest.id == plugin_id && p.enabled)
        {
            let mut scope = Scope::new();
            if let Ok(val) = self.engine.call_fn::<Dynamic>(
                &mut scope,
                &self.plugins[idx].ast,
                "tick",
                (self.plugins[idx].state.clone(),),
            ) {
                if let Some(m) = val.try_cast::<Map>() {
                    self.plugins[idx].state = m;
                    self.plugins[idx].tree =
                        self.eval_render(&self.plugins[idx].ast, &self.plugins[idx].state);
                }
            }
        }
    }

    pub fn force_tick_active(&mut self) {
        let target_idx = self
            .plugins
            .get(self.active_index)
            .filter(|p| p.enabled)
            .map(|_| self.active_index)
            .or_else(|| self.plugins.iter().position(|p| p.enabled));
        if let Some(idx) = target_idx {
            let mut scope = Scope::new();
            if let Ok(val) = self.engine.call_fn::<Dynamic>(
                &mut scope,
                &self.plugins[idx].ast,
                "tick",
                (self.plugins[idx].state.clone(),),
            ) {
                if let Some(m) = val.try_cast::<Map>() {
                    self.plugins[idx].state = m;
                    self.plugins[idx].tree =
                        self.eval_render(&self.plugins[idx].ast, &self.plugins[idx].state);
                    self.plugins[idx].last_tick = Instant::now();
                }
            }
        }
    }

    pub fn force_tick_all(&mut self) {
        for idx in 0..self.plugins.len() {
            if !self.plugins[idx].enabled {
                continue;
            }
            let mut scope = Scope::new();
            if let Ok(val) = self.engine.call_fn::<Dynamic>(
                &mut scope,
                &self.plugins[idx].ast,
                "tick",
                (self.plugins[idx].state.clone(),),
            ) {
                if let Some(m) = val.try_cast::<Map>() {
                    self.plugins[idx].state = m;
                    self.plugins[idx].tree =
                        self.eval_render(&self.plugins[idx].ast, &self.plugins[idx].state);
                }
            }
        }
    }

    pub fn active_pill_badge(&self) -> Option<&str> {
        self.plugins
            .iter()
            .filter(|p| p.enabled)
            .find_map(|p| p.tree.pill_badge.as_deref())
    }

    pub fn enabled_plugins(&self) -> Vec<(usize, &LoadedPlugin)> {
        self.plugins
            .iter()
            .enumerate()
            .filter(|(_, p)| p.enabled)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rhai_plugin_sandbox_and_render() {
        use crate::providers::fixtures::FixturesSnapshot;
        let sample_snap = FixturesSnapshot {
            loading: false,
            error: None,
            matches: vec![MatchFixture {
                league_id: "sl".into(),
                league_label: "SÜPER LİG".into(),
                home_name: "Galatasaray".into(),
                home_abbr: "GS".into(),
                home_color: "#a90432".into(),
                home_logo: String::new(),
                home_score: "0".into(),
                away_name: "Fenerbahçe".into(),
                away_abbr: "FB".into(),
                away_color: "#002d72".into(),
                away_logo: String::new(),
                away_score: "0".into(),
                time_label: "Bugün 20:00".into(),
                state: "pre".into(),
                status_detail: String::new(),
                kickoff_ts: 1,
            }],
        };
        let mut mgr = PluginManager::new(
            PeripheralsHandle::start(true, true, true, true),
            FixturesHandle::from_snapshot(sample_snap),
            AudioHandle::mock(),
            ClipboardHandle::mock(),
            PingHandle::mock(),
            MarketsHandle::mock(),
            SteamHandle::mock(),
            TimerHandle::new(),
            TranslateHandle::mock(),
            ColorPickerHandle::mock(),
        );
        mgr.reload(
            &[],
            &["match-fixtures".to_string(), "market-ticker".to_string()],
        );
        assert_eq!(mgr.plugins[0].manifest.id, "match-fixtures");
        assert_eq!(mgr.plugins[1].manifest.id, "market-ticker");
        assert!(!mgr.plugins.iter().any(|p| p.manifest.id == "audio-mixer"));
        for p in &mgr.plugins {
            println!(
                "PLUGIN id={} enabled={} nodes={} err={:?}",
                p.manifest.id,
                p.enabled,
                p.tree.nodes.len(),
                p.last_error
            );
        }
        let pomo = mgr
            .plugins
            .iter()
            .find(|p| p.manifest.id == "pomodoro")
            .expect("pomodoro should load");
        assert!(pomo.enabled);
        assert!(!pomo.tree.nodes.is_empty());

        let bat = mgr
            .plugins
            .iter()
            .find(|p| p.manifest.id == "battery-devices")
            .expect("battery-devices should load");
        assert!(bat.enabled);
        assert!(!bat.tree.nodes.is_empty());

        let fx = mgr
            .plugins
            .iter()
            .find(|p| p.manifest.id == "match-fixtures")
            .expect("match-fixtures should load");
        assert!(fx.enabled);
        assert!(!fx.tree.nodes.is_empty());
        assert!(matches!(
            fx.tree.nodes[0],
            ui::PluginNode::MatchCards { .. }
        ));

        for id in [
            "battery-devices",
            "match-fixtures",
            "market-ticker",
            "steam-tracker",
            "quick-translate",
        ] {
            let p = mgr
                .plugins
                .iter()
                .find(|p| p.manifest.id == id)
                .unwrap_or_else(|| panic!("plugin {id} should load"));
            assert!(p.enabled, "plugin {id} should be enabled");
            assert!(
                !p.tree.nodes.is_empty(),
                "plugin {id} should render nodes, err={:?}",
                p.last_error
            );
        }

        for (id, manifest_raw, script_raw) in BUILTIN_PLUGINS {
            let m: PluginManifest =
                serde_json::from_str(manifest_raw).expect("builtin manifest must be valid JSON");
            assert_eq!(m.id, id);
            mgr.engine
                .compile(script_raw)
                .expect("builtin Rhai script must compile");
        }
    }
}

pub mod ui;

use crate::providers::peripherals::{DeviceBatteryState, PeripheralsHandle};
use rhai::{Array, Dynamic, Engine, Map, Scope, AST};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ui::{parse_render_tree, PluginRenderTree};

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
    pub fn new(peripherals: PeripheralsHandle) -> Self {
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

        Self {
            engine,
            plugins: Vec::new(),
            active_index: 0,
            peripherals,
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

    pub fn reload(&mut self, disabled_ids: &[String]) {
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
                    if seen_ids.insert(plugin.manifest.id.clone()) {
                        self.plugins.push(plugin);
                    }
                }
            }
        }

        self.plugins
            .sort_by(|a, b| a.manifest.name.cmp(&b.manifest.name));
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

    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        let now = Instant::now();
        for i in 0..self.plugins.len() {
            if !self.plugins[i].enabled {
                continue;
            }
            let interval = Duration::from_millis(self.plugins[i].manifest.tick_ms.max(250));
            if now.duration_since(self.plugins[i].last_tick) >= interval {
                self.plugins[i].last_tick = now;
                let mut scope = Scope::new();
                let res = self.engine.call_fn::<Dynamic>(
                    &mut scope,
                    &self.plugins[i].ast,
                    "tick",
                    (self.plugins[i].state.clone(),),
                );
                if let Ok(val) = res {
                    if let Some(m) = val.try_cast::<Map>() {
                        self.plugins[i].state = m;
                        self.plugins[i].tree =
                            self.eval_render(&self.plugins[i].ast, &self.plugins[i].state);
                        changed = true;
                    }
                }
            }
        }
        changed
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
        let mut mgr = PluginManager::new(PeripheralsHandle::start(true, true, true, true));
        mgr.reload(&[]);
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
    }
}

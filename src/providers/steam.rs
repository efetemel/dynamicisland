use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::w;
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_VALUE_TYPE,
};

#[derive(Debug, Clone)]
pub struct SteamGameEntry {
    pub appid: String,
    pub name: String,
    pub downloading: bool,
    pub progress: f32, // 0.0..=1.0
    pub detail: String,
    pub last_updated: u64,
}

#[derive(Debug, Clone, Default)]
pub struct SteamSnapshot {
    pub installed: bool,
    pub games: Vec<SteamGameEntry>,
}

#[derive(Clone)]
pub struct SteamHandle {
    state: Arc<Mutex<SteamSnapshot>>,
}

impl SteamHandle {
    pub fn start(notify_redraw: Option<Arc<dyn Fn() + Send + Sync>>) -> Self {
        let state = Arc::new(Mutex::new(SteamSnapshot::default()));
        let state_bg = state.clone();

        std::thread::Builder::new()
            .name("steam-worker".into())
            .spawn(move || {
                let mut last_sig = String::new();
                loop {
                    let snap = scan_steam_libraries();
                    let sig = format!(
                        "{}|{}",
                        snap.installed,
                        snap.games
                            .iter()
                            .take(6)
                            .map(|g| format!("{}:{}:{:.2}", g.appid, g.downloading, g.progress))
                            .collect::<Vec<_>>()
                            .join(",")
                    );
                    if sig != last_sig {
                        last_sig = sig;
                        *state_bg.lock().unwrap() = snap;
                        if let Some(ref cb) = notify_redraw {
                            cb();
                        }
                    }
                    std::thread::sleep(Duration::from_secs(5));
                }
            })
            .ok();

        Self { state }
    }

    #[cfg(test)]
    pub fn mock() -> Self {
        Self {
            state: Arc::new(Mutex::new(SteamSnapshot {
                installed: true,
                games: vec![SteamGameEntry {
                    appid: "730".into(),
                    name: "Counter-Strike 2".into(),
                    downloading: true,
                    progress: 0.74,
                    detail: "29.6 / 40.0 GB".into(),
                    last_updated: 100,
                }],
            })),
        }
    }

    pub fn snapshot(&self) -> SteamSnapshot {
        self.state.lock().unwrap().clone()
    }
}

fn find_steam_root() -> Option<PathBuf> {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Valve\\Steam"),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_ok()
        {
            let mut buf = [0u16; 512];
            let mut size = (buf.len() * 2) as u32;
            let mut typ = REG_VALUE_TYPE::default();
            let ok = RegQueryValueExW(
                hkey,
                w!("SteamPath"),
                None,
                Some(&mut typ),
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut size),
            )
            .is_ok();
            let _ = RegCloseKey(hkey);
            if ok && size >= 2 {
                let len = (size as usize / 2).saturating_sub(1);
                let s = String::from_utf16_lossy(&buf[..len])
                    .trim_end_matches('\0')
                    .to_string();
                let p = PathBuf::from(s);
                if p.is_dir() {
                    return Some(p);
                }
            }
        }
    }
    let fallback = PathBuf::from(r"C:\Program Files (x86)\Steam");
    if fallback.is_dir() {
        Some(fallback)
    } else {
        None
    }
}

fn scan_steam_libraries() -> SteamSnapshot {
    let Some(root) = find_steam_root() else {
        return SteamSnapshot::default();
    };
    let mut libs = vec![root.clone()];
    let vdf_path = root.join("steamapps").join("libraryfolders.vdf");
    if let Ok(raw) = std::fs::read_to_string(&vdf_path) {
        for line in raw.lines() {
            if let Some((k, v)) = parse_vdf_kv(line) {
                if k == "path" {
                    let p = PathBuf::from(v.replace("\\\\", "\\"));
                    if p.is_dir() && !libs.contains(&p) {
                        libs.push(p);
                    }
                }
            }
        }
    }

    let mut games = Vec::new();
    for lib in libs {
        let apps_dir = lib.join("steamapps");
        let Ok(entries) = std::fs::read_dir(&apps_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
                if fname.starts_with("appmanifest_") && fname.ends_with(".acf") {
                    if let Some(game) = parse_acf_file(&path) {
                        games.push(game);
                    }
                }
            }
        }
    }

    games.sort_by(|a, b| {
        b.downloading
            .cmp(&a.downloading)
            .then_with(|| b.last_updated.cmp(&a.last_updated))
    });
    games.truncate(12);

    SteamSnapshot {
        installed: true,
        games,
    }
}

fn parse_acf_file(path: &Path) -> Option<SteamGameEntry> {
    let raw = std::fs::read_to_string(path).ok()?;
    parse_acf_str(&raw)
}

pub fn parse_acf_str(raw: &str) -> Option<SteamGameEntry> {
    let mut appid = String::new();
    let mut name = String::new();
    let mut state_flags: u64 = 0;
    let mut bytes_dl: u64 = 0;
    let mut bytes_total: u64 = 0;
    let mut size_on_disk: u64 = 0;
    let mut last_updated: u64 = 0;

    for line in raw.lines() {
        let Some((k, v)) = parse_vdf_kv(line) else {
            continue;
        };
        match k {
            "appid" => appid = v.to_string(),
            "name" => name = v.to_string(),
            "StateFlags" => state_flags = v.parse().unwrap_or(0),
            "BytesDownloaded" => bytes_dl = v.parse().unwrap_or(0),
            "BytesToDownload" => bytes_total = v.parse().unwrap_or(0),
            "SizeOnDisk" => size_on_disk = v.parse().unwrap_or(0),
            "LastUpdated" => last_updated = v.parse().unwrap_or(0),
            _ => {}
        }
    }

    if name.is_empty() {
        return None;
    }

    // StateFlags bits: 2 = UpdateRequired, 1024 = UpdateRunning, 512 = UpdatePaused, 2048 = UpdateStarted
    let active_flags = (state_flags & (1024 | 2048 | 512)) != 0;
    let downloading = bytes_total > 0 && (bytes_dl < bytes_total || active_flags);
    let (progress, detail) = if downloading && bytes_total > 0 {
        let p = (bytes_dl as f64 / bytes_total as f64).clamp(0.0, 1.0) as f32;
        let detail = format!("{} / {}", fmt_gb(bytes_dl), fmt_gb(bytes_total));
        (p, detail)
    } else {
        (1.0, format!("Kurulu · {}", fmt_gb(size_on_disk)))
    };

    Some(SteamGameEntry {
        appid,
        name,
        downloading,
        progress,
        detail,
        last_updated,
    })
}

fn parse_vdf_kv(line: &str) -> Option<(&str, &str)> {
    let t = line.trim();
    if !t.starts_with('"') {
        return None;
    }
    let rest = &t[1..];
    let k_end = rest.find('"')?;
    let key = &rest[..k_end];
    let after_k = rest[k_end + 1..].trim_start();
    if !after_k.starts_with('"') {
        return None;
    }
    let v_rest = &after_k[1..];
    let v_end = v_rest.find('"')?;
    let val = &v_rest[..v_end];
    Some((key, val))
}

fn fmt_gb(bytes: u64) -> String {
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if gb >= 1.0 {
        format!("{:.1} GB", gb)
    } else {
        let mb = bytes as f64 / (1024.0 * 1024.0);
        format!("{:.0} MB", mb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_acf_extracts_active_download_and_installed_game() {
        let acf = r#"
"AppState"
{
    "appid"         "730"
    "name"          "Counter-Strike 2"
    "StateFlags"    "1026"
    "BytesToDownload"   "42949672960"
    "BytesDownloaded"   "21474836480"
    "SizeOnDisk"    "42949672960"
    "LastUpdated"   "1734000000"
}
"#;
        let g = parse_acf_str(acf).unwrap();
        assert_eq!(g.name, "Counter-Strike 2");
        assert!(g.downloading);
        assert!((g.progress - 0.5).abs() < 0.01);
        assert!(g.detail.contains("20.0 GB / 40.0 GB"));
    }
}

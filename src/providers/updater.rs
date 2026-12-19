use serde::Deserialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_LATEST_API: &str =
    "https://api.github.com/repos/efetemel/dynamicisland/releases/latest";
pub const GITHUB_RELEASES_WEB: &str = "https://github.com/efetemel/dynamicisland/releases";

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub notes_preview: String,
    pub html_url: String,
    pub exe_download_url: Option<String>,
    pub exe_size: u64,
}

#[derive(Debug, Clone)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate {
        checked_at: String,
    },
    Available(ReleaseInfo),
    Downloading {
        progress: f32,
        downloaded_kb: u64,
        total_kb: u64,
    },
    ReadyToRestart {
        new_exe_path: PathBuf,
    },
    Error(String),
}

enum UpdateCommand {
    CheckNow { silent_notify: bool },
    DownloadAndInstall,
}

#[derive(Clone)]
pub struct UpdaterHandle {
    state: Arc<Mutex<UpdateState>>,
    tx: Sender<UpdateCommand>,
    ui_notify: Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>,
}

impl UpdaterHandle {
    pub fn start(
        on_main_event: Option<Arc<dyn Fn() + Send + Sync>>,
        on_new_release: Option<Arc<dyn Fn(ReleaseInfo) + Send + Sync>>,
    ) -> Self {
        let state = Arc::new(Mutex::new(UpdateState::Idle));
        let (tx, rx) = mpsc::channel::<UpdateCommand>();
        let ui_notify: Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>> =
            Arc::new(Mutex::new(None));

        let state_bg = state.clone();
        let ui_notify_bg = ui_notify.clone();

        std::thread::Builder::new()
            .name("updater-worker".into())
            .spawn(move || {
                run_updater_worker(rx, state_bg, ui_notify_bg, on_main_event, on_new_release);
            })
            .ok();

        Self {
            state,
            tx,
            ui_notify,
        }
    }

    pub fn set_settings_notify(&self, cb: Option<Arc<dyn Fn() + Send + Sync>>) {
        if let Ok(mut g) = self.ui_notify.lock() {
            *g = cb;
        }
    }

    pub fn snapshot(&self) -> UpdateState {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn check_now(&self, silent_notify: bool) {
        let _ = self.tx.send(UpdateCommand::CheckNow { silent_notify });
    }

    pub fn download_and_install(&self) {
        let _ = self.tx.send(UpdateCommand::DownloadAndInstall);
    }
}

/// Removes any leftover `dynamic-island.old.exe` left behind after an atomic self-update.
pub fn cleanup_old_binary() {
    if let Ok(cur_exe) = std::env::current_exe() {
        let old = old_exe_path(&cur_exe);
        if old.exists() {
            for _ in 0..5 {
                if std::fs::remove_file(&old).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(120));
            }
        }
    }
}

fn old_exe_path(cur_exe: &Path) -> PathBuf {
    let mut p = cur_exe.to_path_buf();
    let stem = cur_exe
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("dynamic-island");
    p.set_file_name(format!("{stem}.old.exe"));
    p
}

fn new_exe_path(cur_exe: &Path) -> PathBuf {
    let mut p = cur_exe.to_path_buf();
    let stem = cur_exe
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("dynamic-island");
    p.set_file_name(format!("{stem}.new.exe"));
    p
}

pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let s = raw.trim().trim_start_matches(['v', 'V']);
    let core = s.split(['-', '+']).next()?.trim();
    if core.is_empty() {
        return None;
    }
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts
        .next()
        .map(|p| p.parse::<u32>().ok())
        .unwrap_or(Some(0))?;
    let patch = parts
        .next()
        .map(|p| p.parse::<u32>().ok())
        .unwrap_or(Some(0))?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

pub fn parse_github_release_json(raw: &str) -> Result<ReleaseInfo, String> {
    let rel: GhRelease =
        serde_json::from_str(raw).map_err(|e| format!("Geçersiz sürüm verisi: {e}"))?;
    let version = rel.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let html_url = if rel.html_url.trim().is_empty() {
        GITHUB_RELEASES_WEB.to_string()
    } else {
        rel.html_url
    };

    // Prefer an asset matching dynamic-island*.exe, else any .exe asset
    let exe_asset = rel
        .assets
        .iter()
        .find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.ends_with(".exe") && n.contains("dynamic")
        })
        .or_else(|| {
            rel.assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        });

    let notes_preview = rel
        .body
        .lines()
        .map(|l| l.trim().trim_start_matches(['#', '-', '*', ' ']))
        .filter(|l| !l.is_empty())
        .take(2)
        .collect::<Vec<_>>()
        .join(" · ");

    Ok(ReleaseInfo {
        tag: rel.tag_name,
        version,
        notes_preview,
        html_url,
        exe_download_url: exe_asset.map(|a| a.browser_download_url.clone()),
        exe_size: exe_asset.map(|a| a.size).unwrap_or(0),
    })
}

pub fn is_valid_pe_header(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == b'M' && bytes[1] == b'Z'
}

fn notify_all(
    ui_notify: &Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>,
    on_main: &Option<Arc<dyn Fn() + Send + Sync>>,
) {
    if let Ok(g) = ui_notify.lock() {
        if let Some(cb) = g.as_ref() {
            cb();
        }
    }
    if let Some(cb) = on_main {
        cb();
    }
}

fn run_updater_worker(
    rx: Receiver<UpdateCommand>,
    state: Arc<Mutex<UpdateState>>,
    ui_notify: Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>,
    on_main_event: Option<Arc<dyn Fn() + Send + Sync>>,
    on_new_release: Option<Arc<dyn Fn(ReleaseInfo) + Send + Sync>>,
) {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout_read(Duration::from_secs(20))
        .build();
    let user_agent = format!("DynamicIsland/{APP_VERSION}");

    while let Ok(cmd) = rx.recv() {
        match cmd {
            UpdateCommand::CheckNow { silent_notify } => {
                *state.lock().unwrap_or_else(|e| e.into_inner()) = UpdateState::Checking;
                notify_all(&ui_notify, &on_main_event);

                let resp = agent
                    .get(GITHUB_LATEST_API)
                    .set("User-Agent", &user_agent)
                    .set("Accept", "application/vnd.github+json")
                    .call();

                match resp {
                    Ok(r) => match r.into_string() {
                        Ok(body) => match parse_github_release_json(&body) {
                            Ok(info) => {
                                if is_newer_version(APP_VERSION, &info.tag) {
                                    *state.lock().unwrap_or_else(|e| e.into_inner()) =
                                        UpdateState::Available(info.clone());
                                    if silent_notify {
                                        if let Some(cb) = &on_new_release {
                                            cb(info);
                                        }
                                    }
                                } else {
                                    let ts = chrono::Local::now().format("%H:%M").to_string();
                                    *state.lock().unwrap_or_else(|e| e.into_inner()) =
                                        UpdateState::UpToDate { checked_at: ts };
                                }
                            }
                            Err(e) => {
                                *state.lock().unwrap_or_else(|e| e.into_inner()) =
                                    UpdateState::Error(e);
                            }
                        },
                        Err(e) => {
                            *state.lock().unwrap_or_else(|e| e.into_inner()) =
                                UpdateState::Error(format!("Yanıt okunamadı: {e}"));
                        }
                    },
                    Err(ureq::Error::Status(404, _)) => {
                        let ts = chrono::Local::now().format("%H:%M").to_string();
                        *state.lock().unwrap_or_else(|e| e.into_inner()) =
                            UpdateState::UpToDate { checked_at: ts };
                    }
                    Err(ureq::Error::Status(403, _)) => {
                        *state.lock().unwrap_or_else(|e| e.into_inner()) = UpdateState::Error(
                            "GitHub API hız limiti aşıldı, biraz sonra tekrar deneyin.".into(),
                        );
                    }
                    Err(e) => {
                        if silent_notify {
                            *state.lock().unwrap_or_else(|e| e.into_inner()) = UpdateState::Idle;
                        } else {
                            *state.lock().unwrap_or_else(|e| e.into_inner()) =
                                UpdateState::Error(format!("Bağlantı hatası: {e}"));
                        }
                    }
                }
                notify_all(&ui_notify, &on_main_event);
            }

            UpdateCommand::DownloadAndInstall => {
                let release = {
                    let g = state.lock().unwrap_or_else(|e| e.into_inner());
                    if let UpdateState::Available(info) = &*g {
                        Some(info.clone())
                    } else {
                        None
                    }
                };
                let Some(info) = release else {
                    continue;
                };
                let Some(url) = info.exe_download_url.clone() else {
                    *state.lock().unwrap_or_else(|e| e.into_inner()) = UpdateState::Error(
                        "Bu sürümde doğrudan .exe dosyası yok; GitHub'dan indirin.".into(),
                    );
                    notify_all(&ui_notify, &on_main_event);
                    continue;
                };

                match download_and_atomic_replace(
                    &agent,
                    &user_agent,
                    &url,
                    info.exe_size,
                    &state,
                    &ui_notify,
                    &on_main_event,
                ) {
                    Ok(exe_path) => {
                        *state.lock().unwrap_or_else(|e| e.into_inner()) =
                            UpdateState::ReadyToRestart {
                                new_exe_path: exe_path,
                            };
                        notify_all(&ui_notify, &on_main_event);
                    }
                    Err(err) => {
                        *state.lock().unwrap_or_else(|e| e.into_inner()) =
                            UpdateState::Error(err);
                        notify_all(&ui_notify, &on_main_event);
                    }
                }
            }
        }
    }
}

fn download_and_atomic_replace(
    agent: &ureq::Agent,
    user_agent: &str,
    url: &str,
    expected_size: u64,
    state: &Arc<Mutex<UpdateState>>,
    ui_notify: &Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>,
    on_main: &Option<Arc<dyn Fn() + Send + Sync>>,
) -> Result<PathBuf, String> {
    let cur_exe = std::env::current_exe().map_err(|e| format!("Uygulama yolu alınamadı: {e}"))?;
    let tmp_new = new_exe_path(&cur_exe);
    let tmp_old = old_exe_path(&cur_exe);

    let resp = agent
        .get(url)
        .set("User-Agent", user_agent)
        .call()
        .map_err(|e| format!("İndirme başlatılamadı: {e}"))?;

    let total_bytes = resp
        .header("Content-Length")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(expected_size);

    let mut file = std::fs::File::create(&tmp_new)
        .map_err(|e| format!("Hedef klasöre yazılamadı (salt okunur olabilir): {e}"))?;

    let mut reader = resp.into_reader();
    let mut buf = [0u8; 32 * 1024];
    let mut downloaded: u64 = 0;
    let mut header = [0u8; 2];
    let mut header_len = 0usize;
    let mut last_pct: i32 = -1;

    use std::io::Write;
    let copy_res: Result<(), String> = (|| {
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("İndirme kesildi: {e}"))?;
            if n == 0 {
                break;
            }
            if header_len < 2 {
                let need = (2 - header_len).min(n);
                header[header_len..header_len + need].copy_from_slice(&buf[..need]);
                header_len += need;
            }
            file.write_all(&buf[..n])
                .map_err(|e| format!("Disk yazma hatası: {e}"))?;
            downloaded += n as u64;

            let progress = if total_bytes > 0 {
                (downloaded as f32 / total_bytes as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let pct = (progress * 100.0).round() as i32;
            if pct != last_pct {
                last_pct = pct;
                *state.lock().unwrap_or_else(|e| e.into_inner()) = UpdateState::Downloading {
                    progress,
                    downloaded_kb: downloaded / 1024,
                    total_kb: total_bytes / 1024,
                };
                notify_all(ui_notify, on_main);
            }
        }
        file.flush()
            .map_err(|e| format!("Disk yazma tamamlanamadı: {e}"))?;
        Ok(())
    })();
    drop(file);
    if let Err(e) = copy_res {
        let _ = std::fs::remove_file(&tmp_new);
        return Err(e);
    }

    // Validate full download size (when Content-Length is known) and PE binary header
    if (total_bytes > 0 && downloaded != total_bytes)
        || downloaded < 200 * 1024
        || !is_valid_pe_header(&header[..header_len])
    {
        let _ = std::fs::remove_file(&tmp_new);
        return Err("İndirilen dosya eksik veya geçerli bir Windows uygulaması değil.".into());
    }

    // Remove any stale .old.exe first
    if tmp_old.exists() {
        let _ = std::fs::remove_file(&tmp_old);
    }

    // Atomic Windows self-replace: rename running exe -> .old.exe, then .new.exe -> current exe
    if let Err(e) = std::fs::rename(&cur_exe, &tmp_old) {
        let _ = std::fs::remove_file(&tmp_new);
        return Err(format!("Mevcut dosya yedeklenemedi: {e}"));
    }

    if let Err(e) = std::fs::rename(&tmp_new, &cur_exe) {
        // Immediate rollback so the installation is never broken
        let _ = std::fs::rename(&tmp_old, &cur_exe);
        let _ = std::fs::remove_file(&tmp_new);
        return Err(format!("Güncelleme yerleştirilemedi (geri alındı): {e}"));
    }

    Ok(cur_exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_semver_and_comparison() {
        assert_eq!(parse_semver("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_semver("v0.3"), Some((0, 3, 0)));
        assert_eq!(parse_semver("1.10.2-beta"), Some((1, 10, 2)));
        assert!(is_newer_version("0.2.0", "v0.3.0"));
        assert!(is_newer_version("0.2.0", "v0.10.0"));
        assert!(is_newer_version("0.2.0", "0.2.1"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("0.3.0", "v0.2.9"));
    }

    #[test]
    fn parse_github_release_extracts_exe_asset_and_fallback() {
        let json = r###"{
            "tag_name": "v0.3.0",
            "html_url": "https://github.com/efetemel/dynamicisland/releases/tag/v0.3.0",
            "body": "## Yenilikler\n- WinUI 3 Kontrol Merkezi\n- Canlı sözler",
            "assets": [
                { "name": "checksums.txt", "browser_download_url": "https://example.com/c.txt", "size": 120 },
                { "name": "dynamic-island.exe", "browser_download_url": "https://example.com/dynamic-island.exe", "size": 3145728 }
            ]
        }"###;
        let info = parse_github_release_json(json).unwrap();
        assert_eq!(info.version, "0.3.0");
        assert_eq!(
            info.exe_download_url.as_deref(),
            Some("https://example.com/dynamic-island.exe")
        );
        assert_eq!(info.exe_size, 3_145_728);
        assert!(info.notes_preview.contains("Yenilikler"));
    }

    #[test]
    fn validate_pe_header_rejects_html_and_accepts_mz() {
        assert!(is_valid_pe_header(b"MZ\x90\x00"));
        assert!(!is_valid_pe_header(b"<!DOCTYPE html>"));
        assert!(!is_valid_pe_header(b""));
    }
}

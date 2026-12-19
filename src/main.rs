#![windows_subsystem = "windows"]
#![allow(dead_code)]

mod config;
mod plugins;
mod providers;
mod settings;
mod ui;

use chrono::{Datelike, Local};
use config::i18n::I18n;
use config::{AppConfig, DisplayMode, IslandTab};
use plugins::PluginManager;
use providers::calendar::shift_month;
use providers::media::MediaCommand;
use providers::Providers;
use settings::window::{open_settings_window, SettingsCallbackData};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ui::animation::IslandAnimator;
use ui::d2d::D2DRenderer;
use ui::island_view::{render_island, DeviceIconSet, HitBox, UiAction, ViewContext};
use ui::tray::{
    TrayIcon, CMD_TRAY_EXIT, CMD_TRAY_RELOAD_PLUGINS, CMD_TRAY_SETTINGS, CMD_TRAY_TOGGLE,
    WM_TRAY_ICON,
};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, BOOL, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, LRESULT, POINT,
    RECT, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Dwm::{DwmFlush, DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, ValidateRect, HDC, HMONITOR,
    MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    AttachThreadInput, CreateMutexW, GetCurrentThreadId,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, ShellExecuteW, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW,
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindow, IsZoomed, LoadCursorW,
    PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, SetWindowLongW, SetWindowPos, ShowWindow, TranslateMessage, CS_HREDRAW,
    CS_VREDRAW, GWL_EXSTYLE, GWLP_USERDATA, HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, MSG,
    PM_REMOVE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_RESTORE,
    SW_SHOW, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, WM_APP, WM_CAPTURECHANGED, WM_COMMAND, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_PAINT, WM_QUIT, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const ISLAND_CLASS: PCWSTR = w!("DynamicIslandOverlayWindow");
const TIMER_POLL: usize = 2;
const WM_APP_REDRAW: u32 = WM_APP + 1;
const WM_APP_SETTINGS_UPDATE: u32 = WM_APP + 2;
const WM_APP_FIXTURES_READY: u32 = WM_APP + 3;
const WM_APP_SHOW_INSTANCE: u32 = WM_APP + 4;
const WM_APP_PLUGINS_READY: u32 = WM_APP + 5;
const WM_APP_UPDATER_EVENT: u32 = WM_APP + 6;
const WM_APP_QC_DATA: u32 = WM_APP + 7;

struct SingleInstanceGuard(HANDLE);

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    unsafe {
        let handle = CreateMutexW(None, false, w!("Local\\DynamicIslandSingleInstanceMutex")).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            if let Ok(existing) = FindWindowW(ISLAND_CLASS, None) {
                if !existing.0.is_null() {
                    let _ = PostMessageW(existing, WM_APP_SHOW_INSTANCE, WPARAM(0), LPARAM(0));
                }
            }
            return None;
        }
        Some(SingleInstanceGuard(handle))
    }
}

const CANVAS_W_DIP: f32 = 660.0;
const CANVAS_H_DIP: f32 = 380.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowOcclusion {
    None,
    Maximized,
    Fullscreen,
}

#[derive(Debug, Clone, Copy)]
enum ActiveDrag {
    Volume { left: f32, width: f32 },
    Brightness { left: f32, width: f32 },
    MediaSeek { left: f32, width: f32 },
}

struct AppState {
    hwnd: HWND,
    renderer: D2DRenderer,
    dpi_scale: f32,
    monitors: Vec<RECT>,
    cfg: AppConfig,
    i18n: I18n,
    providers: Providers,
    plugins: PluginManager,
    quick_controls: providers::quick_controls::QuickControlsHandle,
    updater: providers::updater::UpdaterHandle,
    single_instance: Option<SingleInstanceGuard>,
    qc_section: usize,
    audio_dropdown_open: bool,
    dragging: Option<ActiveDrag>,
    anim: IslandAnimator,
    anim_active: bool,
    dirty: bool,
    last_frame: Instant,
    last_sec_tick: Instant,

    expanded: bool,
    manually_hidden: bool,
    docked_notch: bool,
    notch_hovered: bool,
    window_hidden_for_fs: bool,
    occlusion: WindowOcclusion,
    occlusion_tick_div: u8,
    click_through: bool,
    hover_enter_since: Option<Instant>,
    hover_leave_since: Option<Instant>,
    hover_pos: Option<(f32, f32)>,
    last_hovered_hit: Option<usize>,

    active_tab: IslandTab,
    cal_year: i32,
    cal_month: u32,
    notif_scroll: usize,
    wheel_accum: i32,

    island_bounds: D2D_RECT_F,
    hits: Vec<HitBox>,

    cached_thumb_version: u64,
    cached_thumb: Option<ID2D1Bitmap1>,
    cached_thumb_color: Option<config::theme::Color>,
    device_icons: DeviceIconSet,
    team_logos: std::collections::HashMap<String, ID2D1Bitmap1>,

    screenshot_last: Option<providers::screenshot::ScreenshotResult>,
    screenshot_preview: Option<ID2D1Bitmap1>,
    screenshot_copied_until: Option<Instant>,

    lyrics_mode: bool,
    last_lyrics_track_key: String,
    lyrics_manual_scroll_until: Option<Instant>,

    last_peek_seq: u64,
    peek_until: Option<Instant>,
    battery_alerts: providers::peripherals::BatteryAlertTracker,

    tray: Option<TrayIcon>,
    settings_hwnd: Option<HWND>,
    pending_settings: Arc<Mutex<Option<SettingsCallbackData>>>,
}

fn enumerate_monitors() -> Vec<RECT> {
    unsafe extern "system" fn cb(
        hmon: HMONITOR,
        _: HDC,
        _: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let list = &mut *(data.0 as *mut Vec<RECT>);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            list.push(info.rcMonitor);
        }
        BOOL(1)
    }

    let mut list = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut list as *mut _ as isize));
    }
    if list.is_empty() {
        list.push(RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        });
    }
    list
}

fn main() {
    providers::updater::cleanup_old_binary();

    let Some(instance_guard) = acquire_single_instance() else {
        return;
    };

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let cfg = AppConfig::load();
    let i18n = I18n::load(&cfg.language);
    let monitors = enumerate_monitors();
    let mon = monitors[cfg.monitor_index.min(monitors.len() - 1)];

    unsafe {
        let hinstance = GetModuleHandleW(None).expect("GetModuleHandleW");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(island_wnd_proc),
            hInstance: hinstance.into(),
            hIcon: ui::tray::load_app_icon(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: ISLAND_CLASS,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let initial_w = CANVAS_W_DIP as i32;
        let initial_h = CANVAS_H_DIP as i32;
        let x = mon.left + ((mon.right - mon.left) - initial_w) / 2;
        let y = mon.top;

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_LAYERED
                | WS_EX_TRANSPARENT,
            ISLAND_CLASS,
            w!("Dynamic Island"),
            WS_POPUP,
            x,
            y,
            initial_w,
            initial_h,
            None,
            None,
            hinstance,
            None,
        )
        .expect("CreateWindowExW");

        let dpi_scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
        let phys_w = (CANVAS_W_DIP * dpi_scale).round() as i32;
        let phys_h = (CANVAS_H_DIP * dpi_scale).round() as i32;
        let px = mon.left + ((mon.right - mon.left) - phys_w) / 2;
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            px,
            mon.top,
            phys_w,
            phys_h,
            SWP_NOACTIVATE,
        );

        let renderer = D2DRenderer::new(hwnd, phys_w as u32, phys_h as u32, dpi_scale)
            .expect("D2DRenderer::new");

        let device_icons = DeviceIconSet {
            mouse: renderer.decode_bitmap(include_bytes!("../assets/devices/aj159pro.png")),
            headset: renderer
                .decode_bitmap(include_bytes!("../assets/devices/blackshark_v2_pro.png")),
            keyboard: renderer
                .decode_bitmap(include_bytes!("../assets/devices/rampage_loyal_pro.png")),
        };

        let hwnd_raw = hwnd.0 as isize;
        let notify_redraw: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let _ = PostMessageW(HWND(hwnd_raw as *mut _), WM_APP_REDRAW, WPARAM(0), LPARAM(0));
        });

        let providers = Providers::start(&cfg, notify_redraw);
        let peripherals = providers::peripherals::PeripheralsHandle::start(
            cfg.peripherals_enabled,
            cfg.peripherals_mouse,
            cfg.peripherals_headset,
            cfg.peripherals_keyboard,
        );
        let notify_fixtures: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let _ = PostMessageW(
                HWND(hwnd_raw as *mut _),
                WM_APP_FIXTURES_READY,
                WPARAM(0),
                LPARAM(0),
            );
        });
        let notify_plugins: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let _ = PostMessageW(
                HWND(hwnd_raw as *mut _),
                WM_APP_PLUGINS_READY,
                WPARAM(0),
                LPARAM(0),
            );
        });
        let notify_qc: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let _ = PostMessageW(
                HWND(hwnd_raw as *mut _),
                WM_APP_QC_DATA,
                WPARAM(0),
                LPARAM(0),
            );
        });
        let fixtures = providers::fixtures::FixturesHandle::start(Some(notify_fixtures));
        let audio = providers::audio::AudioHandle::start(Some(notify_qc.clone()));
        let clipboard = providers::clipboard::ClipboardHandle::start(Some(notify_qc.clone()));
        let ping = providers::ping::PingHandle::start(Some(notify_qc));
        let markets = providers::markets::MarketsHandle::start(Some(notify_plugins.clone()));
        let steam = providers::steam::SteamHandle::start(Some(notify_plugins.clone()));
        let timer = providers::timer::TimerHandle::new();
        let translate =
            providers::translate::TranslateHandle::start(clipboard.clone(), Some(notify_plugins));
        let colorpicker = providers::colorpicker::ColorPickerHandle::new();
        let mut plugins = PluginManager::new(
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
        );
        plugins.reload(&cfg.disabled_plugins, &cfg.plugin_order);

        let mut anim = IslandAnimator::new(
            cfg.pill_width,
            cfg.pill_height,
            cfg.pill_corner_radius,
            cfg.top_offset,
        );
        {
            let s = &providers.system.snapshot;
            anim.update_system_metrics(
                format!("{:.1}%", s.cpu_percent),
                format!("{:.1} / {:.1} GB", s.ram_used_gb, s.ram_total_gb),
                s.ram_percent,
                providers::system::format_speed(s.download_bps),
                providers::system::format_speed(s.upload_bps),
                false,
            );
            let now = Local::now();
            let t_str = if cfg.show_seconds {
                now.format("%H:%M:%S").to_string()
            } else {
                now.format("%H:%M").to_string()
            };
            anim.update_clock(t_str, false);
        }
        let today = Local::now().date_naive();
        let tray = TrayIcon::new(hwnd, i18n.t("app_name"));
        let hwnd_qc_raw = hwnd.0 as isize;
        let quick_controls = providers::quick_controls::QuickControlsHandle::start(Some(Arc::new(
            move || {
                let _ = PostMessageW(
                    HWND(hwnd_qc_raw as *mut _),
                    WM_APP_REDRAW,
                    WPARAM(0),
                    LPARAM(0),
                );
            },
        )));

        let hwnd_upd_raw = hwnd.0 as isize;
        let notif_for_upd = providers.notifications.clone();
        let upd_title = i18n.t("upd_notif_title").to_string();
        let updater = providers::updater::UpdaterHandle::start(
            Some(Arc::new(move || {
                let _ = PostMessageW(
                    HWND(hwnd_upd_raw as *mut _),
                    WM_APP_UPDATER_EVENT,
                    WPARAM(0),
                    LPARAM(0),
                );
            })),
            Some(Arc::new(move |rel| {
                let mut n = notif_for_upd.lock().unwrap_or_else(|e| e.into_inner());
                let body = if rel.notes_preview.is_empty() {
                    "Ayarlar > Hakkında bölümünden tek tıkla güncelleyin.".to_string()
                } else {
                    rel.notes_preview
                };
                n.push_local_notification(
                    "Dinamik Ada",
                    format!("{upd_title} — {}", rel.tag),
                    body,
                );
                let _ = PostMessageW(
                    HWND(hwnd_upd_raw as *mut _),
                    WM_APP_REDRAW,
                    WPARAM(0),
                    LPARAM(0),
                );
            })),
        );

        if cfg.auto_check_updates {
            let upd_boot = updater.clone();
            std::thread::Builder::new()
                .name("updater-boot-delay".into())
                .spawn(move || {
                    std::thread::sleep(Duration::from_secs(8));
                    upd_boot.check_now(true);
                })
                .ok();
        }

        let initial_notch = cfg.display_mode == DisplayMode::TeardropNotch;
        let mut state = Box::new(AppState {
            hwnd,
            renderer,
            dpi_scale,
            monitors,
            active_tab: cfg.resolve_default_tab(false),
            cfg,
            i18n,
            providers,
            plugins,
            quick_controls,
            updater,
            single_instance: Some(instance_guard),
            qc_section: 0,
            audio_dropdown_open: false,
            dragging: None,
            anim,
            anim_active: false,
            dirty: false,
            last_frame: Instant::now(),
            last_sec_tick: Instant::now(),
            expanded: false,
            manually_hidden: false,
            docked_notch: initial_notch,
            notch_hovered: false,
            window_hidden_for_fs: false,
            occlusion: WindowOcclusion::None,
            occlusion_tick_div: 0,
            click_through: true,
            hover_enter_since: None,
            hover_leave_since: None,
            hover_pos: None,
            last_hovered_hit: None,
            cal_year: today.year(),
            cal_month: today.month(),
            notif_scroll: 0,
            wheel_accum: 0,
            island_bounds: D2D_RECT_F::default(),
            hits: Vec::new(),
            cached_thumb_version: 0,
            cached_thumb: None,
            cached_thumb_color: None,
            device_icons,
            team_logos: std::collections::HashMap::new(),
            screenshot_last: None,
            screenshot_preview: None,
            screenshot_copied_until: None,
            lyrics_mode: false,
            last_lyrics_track_key: String::new(),
            lyrics_manual_scroll_until: None,
            last_peek_seq: 0,
            peek_until: None,
            battery_alerts: providers::peripherals::BatteryAlertTracker::default(),
            tray: Some(tray),
            settings_hwnd: None,
            pending_settings: Arc::new(Mutex::new(None)),
        });

        state.anim.theme_dark_anim.snap(if state.cfg.color_mode == config::theme::ColorMode::Dark { 1.0 } else { 0.0 });
        {
            let a = state.plugins.audio.snapshot();
            state.anim.mic_mute_anim.snap(if a.mic_muted { 1.0 } else { 0.0 });
            state.anim.vol_mute_anim.snap(if a.master_muted { 1.0 } else { 0.0 });
        }
        state.sync_targets();
        state.render_frame(false);

        let ptr = Box::into_raw(state);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        // Low-overhead 20ms hover/click-through & 1Hz telemetry scheduler
        SetTimer(hwnd, TIMER_POLL, 20, None);

        // Hybrid event-driven + DWM VSync-locked (60/120/144Hz) loop:
        // Sleeps in GetMessageW when idle (0% GPU), locks to DwmFlush while animating!
        let mut msg = MSG::default();
        'main_loop: loop {
            let cur_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
            let (animating, dirty) = if !cur_ptr.is_null() {
                ((*cur_ptr).anim_active, (*cur_ptr).dirty)
            } else {
                (false, false)
            };

            if animating || dirty {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        break 'main_loop;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let cur_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
                if cur_ptr.is_null() {
                    break;
                }
                let st = &mut *cur_ptr;
                if st.anim_active {
                    st.anim_tick();
                    let _ = DwmFlush();
                } else if st.dirty {
                    st.dirty = false;
                    st.render_frame(false);
                }
            } else {
                if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

impl AppState {
    fn active_monitor_rect(&self) -> RECT {
        if self.monitors.is_empty() {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        } else {
            self.monitors[self.cfg.monitor_index.min(self.monitors.len() - 1)]
        }
    }

    fn is_equalizer_visible(&self, has_session: bool, is_playing: bool, show_peek: bool) -> bool {
        if !has_session
            || !is_playing
            || self.window_hidden_for_fs
            || self.anim.visibility.value <= 0.1
        {
            return false;
        }
        if !self.expanded {
            // Only visible in compact pill (not tucked into a 68x11 teardrop notch)
            !self.docked_notch || show_peek
        } else {
            // Visible as corner equalizer badge in unified Media tab across all themes
            self.active_tab == IslandTab::Media && !self.lyrics_mode
        }
    }

    fn recover_d2d_target(&mut self) {
        let phys_w = (CANVAS_W_DIP * self.dpi_scale).round() as u32;
        let phys_h = (CANVAS_H_DIP * self.dpi_scale).round() as u32;
        if let Ok(new_renderer) = D2DRenderer::new(self.hwnd, phys_w, phys_h, self.dpi_scale) {
            self.renderer = new_renderer;
            self.cached_thumb = None;
            self.cached_thumb_version = 0;
            self.screenshot_preview = None;
            self.team_logos.clear();
            self.device_icons = DeviceIconSet {
                mouse: self
                    .renderer
                    .decode_bitmap(include_bytes!("../assets/devices/aj159pro.png")),
                headset: self
                    .renderer
                    .decode_bitmap(include_bytes!("../assets/devices/blackshark_v2_pro.png")),
                keyboard: self
                    .renderer
                    .decode_bitmap(include_bytes!("../assets/devices/rampage_loyal_pro.png")),
            };
            self.dirty = true;
        }
    }

    fn reposition_to_monitor(&mut self) {
        self.monitors = enumerate_monitors();
        let mon = self.active_monitor_rect();
        let new_dpi = unsafe { GetDpiForWindow(self.hwnd).max(96) as f32 / 96.0 };
        let dpi_changed = (new_dpi - self.dpi_scale).abs() > 0.01;
        if dpi_changed {
            self.dpi_scale = new_dpi;
        }
        let phys_w = (CANVAS_W_DIP * self.dpi_scale).round() as i32;
        let phys_h = (CANVAS_H_DIP * self.dpi_scale).round() as i32;
        let px = mon.left + ((mon.right - mon.left) - phys_w) / 2;
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                px,
                mon.top,
                phys_w,
                phys_h,
                SWP_NOACTIVATE,
            );
        }
        if dpi_changed {
            let _ = self
                .renderer
                .resize(phys_w as u32, phys_h as u32, self.dpi_scale);
        }
    }

    fn start_anim(&mut self) {
        if !self.anim_active {
            self.anim_active = true;
            self.last_frame = Instant::now();
        }
    }

    fn stop_anim(&mut self) {
        self.anim_active = false;
    }

    fn detect_occlusion(&self) -> WindowOcclusion {
        unsafe {
            // 1. Exclusive D3D fullscreen (games)
            if self.cfg.hide_in_fullscreen {
                if let Ok(state) = SHQueryUserNotificationState() {
                    if state == QUNS_RUNNING_D3D_FULL_SCREEN {
                        return WindowOcclusion::Fullscreen;
                    }
                }
            }

            // 2. Inspect foreground window on the island's monitor (CS2, DX12/Vulkan/4:3 stretched, YouTube fullscreen, maximized)
            let fg = GetForegroundWindow();
            if fg.0.is_null() || fg == self.hwnd || Some(fg) == self.settings_hwnd {
                return WindowOcclusion::None;
            }

            // Ignore Desktop & Taskbar
            let mut cls_buf = [0u16; 64];
            let len = GetClassNameW(fg, &mut cls_buf) as usize;
            if len > 0 {
                let cls = String::from_utf16_lossy(&cls_buf[..len]);
                if matches!(
                    cls.as_str(),
                    "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
                ) {
                    return WindowOcclusion::None;
                }
            }

            // Compare live HMONITOR handles so resolution changes (e.g. CS2 4:3 stretched) never break matching!
            let island_mon_handle = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST);
            let fg_mon_handle = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
            if fg_mon_handle != island_mon_handle {
                return WindowOcclusion::None;
            }

            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(fg_mon_handle, &mut mi).as_bool() {
                return WindowOcclusion::None;
            }

            let mut wrect = RECT::default();
            if GetWindowRect(fg, &mut wrect).is_err() {
                return WindowOcclusion::None;
            }

            let mut ext_rect = wrect;
            let _ = DwmGetWindowAttribute(
                fg,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                &mut ext_rect as *mut RECT as *mut _,
                std::mem::size_of::<RECT>() as u32,
            );

            // Borderless / Flip-Model / Stretched / HTML5 fullscreen
            if self.cfg.hide_in_fullscreen
                && (is_rect_covering_monitor(wrect, mi.rcMonitor)
                    || is_rect_covering_monitor(ext_rect, mi.rcMonitor))
            {
                return WindowOcclusion::Fullscreen;
            }

            // Maximized window (Brave, Chrome, VS Code covering the screen)
            if self.cfg.hide_when_maximized && IsZoomed(fg).as_bool() {
                return WindowOcclusion::Maximized;
            }
        }
        WindowOcclusion::None
    }

    fn is_fullscreen_blocked(&self) -> bool {
        self.occlusion == WindowOcclusion::Fullscreen
    }

    fn is_effectively_autohide(&self) -> bool {
        self.cfg.display_mode == DisplayMode::AutoHide
            || self.occlusion == WindowOcclusion::Maximized
    }

    fn ensure_topmost(&self) {
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    fn set_click_through(&mut self, enable: bool) {
        if self.click_through == enable {
            return;
        }
        self.click_through = enable;
        let base = WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_LAYERED;
        let style = if enable {
            base | WS_EX_TRANSPARENT
        } else {
            base
        };
        unsafe {
            SetWindowLongW(self.hwnd, GWL_EXSTYLE, style.0 as i32);
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }

    fn sync_targets(&mut self) {
        let fs_blocked = self.is_fullscreen_blocked();
        if fs_blocked && !self.window_hidden_for_fs {
            self.window_hidden_for_fs = true;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        } else if !fs_blocked && self.window_hidden_for_fs {
            self.window_hidden_for_fs = false;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.ensure_topmost();
        }

        let peek_active = self
            .peek_until
            .map(|t| Instant::now() < t)
            .unwrap_or(false);

        let hidden = self.manually_hidden
            || fs_blocked
            || (!self.expanded
                && !self.docked_notch
                && !peek_active
                && self.is_effectively_autohide());

        if hidden {
            self.anim.visibility.set_target(0.0);
            self.anim.expand.set_target(0.0);
            self.anim.width.set_target(self.cfg.pill_width * 0.7);
            self.anim.height.set_target(12.0);
            self.anim.radius.set_target(6.0);
            self.anim.y_offset.set_target(self.cfg.top_offset);
        } else if self.expanded {
            self.ensure_topmost();
            self.anim.visibility.set_target(1.0);
            self.anim.expand.set_target(1.0);
            self.anim.width.set_target(self.cfg.panel_width);
            self.anim.height.set_target(self.cfg.panel_height);
            self.anim.radius.set_target(self.cfg.panel_corner_radius);
            self.anim.y_offset.set_target(self.cfg.top_offset);
        } else if self.docked_notch && !peek_active {
            self.ensure_topmost();
            self.anim.visibility.set_target(1.0);
            self.anim.expand.set_target(0.0);
            if self.notch_hovered {
                self.anim.width.set_target(96.0);
                self.anim.height.set_target(24.0);
                self.anim.radius.set_target(14.0);
            } else {
                self.anim.width.set_target(68.0);
                self.anim.height.set_target(11.0);
                self.anim.radius.set_target(10.0);
            }
            self.anim.y_offset.set_target(0.0);
        } else {
            self.ensure_topmost();
            self.anim.visibility.set_target(1.0);
            self.anim.expand.set_target(0.0);
            let (pill_w, pill_h, pill_r) = if peek_active {
                (356.0_f32.max(self.cfg.pill_width + 72.0).min(430.0), 56.0, 20.0)
            } else {
                (
                    self.cfg.pill_width,
                    self.cfg.pill_height,
                    self.cfg.pill_corner_radius,
                )
            };
            self.anim.width.set_target(pill_w);
            self.anim.height.set_target(pill_h);
            self.anim.radius.set_target(pill_r);
            self.anim.y_offset.set_target(self.cfg.top_offset);
        }
        self.start_anim();
    }

    fn poll_tick(&mut self) {
        let now = Instant::now();

        // 0. Check foreground window fullscreen / maximized occlusion every ~100ms
        self.occlusion_tick_div = self.occlusion_tick_div.wrapping_add(1);
        if self.occlusion_tick_div % 5 == 0 {
            let new_occ = self.detect_occlusion();
            if new_occ != self.occlusion {
                self.occlusion = new_occ;
                if new_occ == WindowOcclusion::Fullscreen {
                    self.expanded = false;
                    self.audio_dropdown_open = false;
                    self.hover_pos = None;
                    self.last_hovered_hit = None;
                    self.hover_enter_since = None;
                    self.hover_leave_since = None;
                }
                self.sync_targets();
            }
        }

        // Keep Ping & Translate workers awake ONLY while the user is actually viewing their panel
        let ping_visible = self.expanded
            && self.active_tab == IslandTab::ControlCenter
            && self.qc_section == 2;
        self.plugins.ping.set_visible(ping_visible);
        let translate_visible = self.expanded
            && self.active_tab == IslandTab::Plugins
            && self.plugins.active_plugin_id() == Some("quick-translate");
        self.plugins.translate.set_visible(translate_visible);

        // 1. Check notification peek arrival
        {
            let notif = self
                .providers
                .notifications
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if notif.latest_peek_seq != self.last_peek_seq {
                self.last_peek_seq = notif.latest_peek_seq;
                let secs = self.cfg.notif_peek_duration_secs.clamp(2, 12) as u64;
                self.peek_until = Some(now + Duration::from_secs(secs));
                drop(notif);
                self.sync_targets();
            }
        }
        if let Some(until) = self.peek_until {
            if now >= until {
                self.peek_until = None;
                self.sync_targets();
            }
        }

        // 2. Top-center mouse hover detection (zero global hook needed; skipped while fully hidden)
        let mut pt = POINT::default();
        if !self.manually_hidden
            && !self.is_fullscreen_blocked()
            && unsafe { GetCursorPos(&mut pt).is_ok() }
        {
            let mon = self.active_monitor_rect();
            let phys_w = (CANVAS_W_DIP * self.dpi_scale).round() as i32;
            let win_left = mon.left + ((mon.right - mon.left) - phys_w) / 2;
            let win_top = mon.top;
            let local_x = (pt.x - win_left) as f32 / self.dpi_scale;
            let local_y = (pt.y - win_top) as f32 / self.dpi_scale;

            let center_x = CANVAS_W_DIP * 0.5 + self.cfg.horizontal_offset;
            let half_trig = self.cfg.hover_trigger_width * 0.5;
            // Strict top-edge trigger when in AutoHide or tucked behind a Maximized app (top 2px of screen)
            let in_top_edge = self.is_effectively_autohide()
                && (local_x - center_x).abs() <= half_trig
                && local_y >= 0.0
                && local_y <= 2.0;

            let in_island_exact = self.anim.visibility.value > 0.05
                && local_x >= self.island_bounds.left
                && local_x <= self.island_bounds.right
                && local_y >= self.island_bounds.top
                && local_y <= self.island_bounds.bottom;

            let in_island_close_margin = local_x >= self.island_bounds.left - 4.0
                && local_x <= self.island_bounds.right + 4.0
                && local_y >= self.island_bounds.top - 4.0
                && local_y <= self.island_bounds.bottom + 4.0;

            // Dynamically pass ALL clicks through when cursor is outside the exact visible island!
            let in_notch_zone = self.docked_notch
                && !self.expanded
                && !self.manually_hidden
                && !self.is_fullscreen_blocked()
                && (local_x - center_x).abs() <= 54.0
                && local_y >= 0.0
                && local_y <= 26.0;

            self.set_click_through(!(in_island_exact || in_notch_zone));

            if !self.manually_hidden && !self.is_fullscreen_blocked() {
                if self.docked_notch && !self.expanded {
                    // Teardrop notch mode: hover peeks slightly downward; click restores!
                    if in_notch_zone != self.notch_hovered {
                        self.notch_hovered = in_notch_zone;
                        self.sync_targets();
                    }
                    self.hover_enter_since = None;
                } else if !self.expanded {
                    if in_island_exact || in_top_edge {
                        let since = *self.hover_enter_since.get_or_insert(now);
                        if now.duration_since(since)
                            >= Duration::from_millis(self.cfg.hover_open_delay_ms as u64)
                        {
                            if self.cfg.smart_default_tab {
                                let has_media = self
                                    .providers
                                    .media
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .has_session;
                                self.active_tab = self.cfg.resolve_default_tab(has_media);
                            }
                            self.expanded = true;
                            self.hover_enter_since = None;
                            self.hover_leave_since = None;
                            self.sync_targets();
                        }
                    } else {
                        self.hover_enter_since = None;
                    }
                } else if in_island_close_margin || in_top_edge {
                    self.hover_leave_since = None;
                } else {
                    let since = *self.hover_leave_since.get_or_insert(now);
                    if now.duration_since(since)
                        >= Duration::from_millis(self.cfg.hover_close_delay_ms as u64)
                    {
                        self.expanded = false;
                        self.audio_dropdown_open = false;
                        self.hover_leave_since = None;
                        self.hover_pos = None;
                        self.last_hovered_hit = None;
                        self.sync_targets();
                    }
                }
            }
        }

        // 3. 1 Hz periodic updates (only sample system stats when visible!)
        if now.duration_since(self.last_sec_tick) >= Duration::from_secs(1) {
            self.last_sec_tick = now;
            let visible = self.anim.visibility.value > 0.05;
            let mut needs_redraw = false;
            let mut trigger_anim = false;

            if visible && (self.expanded || self.cfg.show_system_in_pill) {
                self.providers.system.sample();
                let s = &self.providers.system.snapshot;
                if self.anim.update_system_metrics(
                    format!("{:.1}%", s.cpu_percent),
                    format!("{:.1} / {:.1} GB", s.ram_used_gb, s.ram_total_gb),
                    s.ram_percent,
                    providers::system::format_speed(s.download_bps),
                    providers::system::format_speed(s.upload_bps),
                    self.cfg.smooth_metrics,
                ) {
                    trigger_anim = true;
                }
                needs_redraw = true;
            }
            if self.expanded && !self.is_fullscreen_blocked() {
                self.ensure_topmost();
            }
            // Only evaluate Rhai plugins when the Plugins tab is actually open & visible
            if self.expanded && self.active_tab == IslandTab::Plugins && self.plugins.tick() {
                needs_redraw = true;
            }
            // Keep mic & master mute spring icons synced even when toggled externally (keyboard / taskbar)
            if self.expanded && self.active_tab == IslandTab::ControlCenter {
                let a = self.plugins.audio.snapshot();
                let want_mic = if a.mic_muted { 1.0 } else { 0.0 };
                let want_vol = if a.master_muted { 1.0 } else { 0.0 };
                if (self.anim.mic_mute_anim.target - want_mic).abs() > 0.01 {
                    self.anim.mic_mute_anim.set_target(want_mic);
                    trigger_anim = true;
                }
                if (self.anim.vol_mute_anim.target - want_vol).abs() > 0.01 {
                    self.anim.vol_mute_anim.set_target(want_vol);
                    trigger_anim = true;
                }
            }
            if let Some(msg) = self.plugins.timer.take_finished_alert() {
                self.providers
                    .notifications
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push_local_notification("Zamanlayıcı", "Süre Doldu", msg);
                self.plugins.force_tick_plugin("quick-timer");
                needs_redraw = true;
            }
            if self.expanded
                && self.active_tab == IslandTab::ControlCenter
                && self.qc_section == 3
                && self.plugins.timer.is_running()
            {
                needs_redraw = true;
            }
            if self.cfg.peripherals_enabled {
                let p_snap = self.plugins.peripherals.snapshot();
                let alerts = self.battery_alerts.check(&p_snap);
                if !alerts.is_empty() {
                    let mut n = self
                        .providers
                        .notifications
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    for a in alerts {
                        let (title, body) = match a.threshold {
                            10 => (
                                format!("{} — Kritik Pil (%{})", a.device_name, a.battery),
                                "Şarj çok düşük, en kısa sürede şarja takın.",
                            ),
                            20 => (
                                format!("{} — Düşük Pil (%{})", a.device_name, a.battery),
                                "Pil azalıyor, şarja takmanız önerilir.",
                            ),
                            _ => (
                                format!("{} — Pil %{}", a.device_name, a.battery),
                                "Pil yarıya indi.",
                            ),
                        };
                        n.push_local_notification("Pil Durumu", title, body);
                    }
                    needs_redraw = true;
                }
            }
            let clock_visible = visible && (self.expanded || !self.docked_notch);
            if clock_visible {
                let now_local = Local::now();
                let time_str = if self.cfg.show_seconds {
                    now_local.format("%H:%M:%S").to_string()
                } else {
                    now_local.format("%H:%M").to_string()
                };
                let time_changed = time_str != self.anim.clock_curr;
                if self.anim.update_clock(time_str, self.cfg.smooth_metrics) {
                    trigger_anim = true;
                } else if time_changed {
                    needs_redraw = true;
                }
            }
            if trigger_anim {
                self.start_anim();
            } else if needs_redraw && !self.anim_active {
                self.dirty = true;
            }
        }

        // 4. Synced lyrics / Turkish subtitles live line tracking (20ms cadence when visible)
        if self.expanded && self.active_tab == IslandTab::Media {
            self.sync_lyrics_request(false);
            let manual_scrolling = self
                .lyrics_manual_scroll_until
                .map(|t| now < t)
                .unwrap_or(false);
            if !manual_scrolling {
                let (has_session, is_playing, live_pos) = {
                    let m = self
                        .providers
                        .media
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    (m.has_session, m.is_playing, m.live_position_secs())
                };
                if has_session {
                    let active_idx = {
                        let l = self
                            .providers
                            .lyrics
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        l.active_index(live_pos)
                    };
                    if let Some(idx) = active_idx {
                        let target = idx as f32;
                        if (self.anim.lyrics_scroll.target - target).abs() > 0.01 {
                            self.anim.lyrics_scroll.set_target(target);
                            self.start_anim();
                        }
                    } else if is_playing && !self.anim_active {
                        self.dirty = true;
                    }
                }
            }
        }
    }

    fn sync_lyrics_request(&mut self, force_retry: bool) {
        if !self.lyrics_mode && !(self.expanded && self.active_tab == IslandTab::Media) {
            return;
        }
        // Fast zero-allocation track-key check before cloning strings
        let req = {
            let m = self
                .providers
                .media
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !m.has_session {
                return;
            }
            let same_key = !force_retry
                && self.last_lyrics_track_key.len()
                    == m.title.len() + m.artist.len() + m.source_app.len() + 2
                && self.last_lyrics_track_key.starts_with(&m.title)
                && self.last_lyrics_track_key[m.title.len()..].starts_with('|')
                && self.last_lyrics_track_key[m.title.len() + 1..].starts_with(&m.artist)
                && self.last_lyrics_track_key[m.title.len() + 1 + m.artist.len()..]
                    .starts_with('|')
                && self.last_lyrics_track_key[m.title.len() + 2 + m.artist.len()..] == m.source_app;
            if same_key {
                return;
            }
            let key = format!("{}|{}|{}", m.title, m.artist, m.source_app);
            providers::lyrics::LyricsRequest {
                track_key: key,
                title: m.title.clone(),
                artist: m.artist.clone(),
                source_app: m.source_app.clone(),
                duration_secs: m.duration_secs,
                force_retry,
            }
        };
        self.last_lyrics_track_key = req.track_key.clone();
        self.anim.lyrics_scroll.snap(0.0);
        let _ = self.providers.lyrics_tx.send(req);
    }

    fn anim_tick(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;

        let show_peek = self
            .peek_until
            .map(|t| now < t)
            .unwrap_or(false);
        let eq_active = {
            let m = self
                .providers
                .media
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            self.is_equalizer_visible(m.has_session, m.is_playing, show_peek)
        };

        let moving = self.anim.step(
            dt,
            self.cfg.animation_profile,
            self.cfg.animation_speed,
            eq_active,
        );
        self.dirty = false;
        self.render_frame(true);

        if !moving {
            self.stop_anim();
        }
    }

    fn render_frame(&mut self, immediate_present: bool) {
        // Zero-copy media metadata; only decode thumbnail bytes when track actually changes
        let (media, new_thumb_bytes) = {
            let guard = self
                .providers
                .media
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let meta = guard.clone_meta();
            let bytes = if guard.thumbnail_version != self.cached_thumb_version {
                guard.thumbnail_bytes.clone()
            } else {
                None
            };
            (meta, bytes)
        };
        if media.thumbnail_version != self.cached_thumb_version {
            self.cached_thumb_version = media.thumbnail_version;
            if let Some((bmp, col)) = new_thumb_bytes
                .as_ref()
                .and_then(|bytes| self.renderer.decode_bitmap_with_accent(bytes.as_slice()))
            {
                self.cached_thumb = Some(bmp);
                self.cached_thumb_color = Some(col);
            } else {
                self.cached_thumb = None;
                self.cached_thumb_color = None;
            }
        }

        let need_weather = !self.expanded
            || matches!(self.active_tab, IslandTab::Overview | IslandTab::Weather);
        let weather = if need_weather {
            self.providers
                .weather
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        } else {
            providers::weather::WeatherSnapshot::default()
        };
        let show_peek = self
            .peek_until
            .map(|t| Instant::now() < t)
            .unwrap_or(false);
        let need_notifs = show_peek
            || (self.expanded && self.active_tab == IslandTab::Notifications);
        let notifications = if need_notifs {
            self.providers
                .notifications
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        } else {
            providers::notifications::NotificationsSnapshot::default()
        };
        let need_lyrics = self.expanded && self.active_tab == IslandTab::Media;
        let lyrics = if need_lyrics {
            self.providers
                .lyrics
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        } else {
            providers::lyrics::LyricsSnapshot::default()
        };
        let quick_controls_snap = if self.expanded && self.active_tab == IslandTab::ControlCenter {
            self.quick_controls.snapshot()
        } else {
            providers::quick_controls::QuickControlsSnapshot::default()
        };

        let palette = self.cfg.palette();

        let ctx = ViewContext {
            cfg: &self.cfg,
            i18n: &self.i18n,
            palette: &palette,
            anim: &self.anim,
            active_tab: self.active_tab,
            cal_year: self.cal_year,
            cal_month: self.cal_month,
            hover_pos: self.hover_pos,
            media: &media,
            media_thumb: self.cached_thumb.as_ref(),
            media_art_color: self.cached_thumb_color,
            lyrics: &lyrics,
            lyrics_mode: self.lyrics_mode,
            device_icons: &self.device_icons,
            team_logos: &self.team_logos,
            system: &self.providers.system.snapshot,
            weather: &weather,
            notifications: &notifications,
            notif_scroll: self.notif_scroll,
            show_notif_peek: show_peek,
            screenshot_last: self.screenshot_last.as_ref(),
            screenshot_preview: self.screenshot_preview.as_ref(),
            screenshot_copied_flash: self
                .screenshot_copied_until
                .map(|t| Instant::now() < t)
                .unwrap_or(false),
            plugins: &self.plugins,
            quick_controls: &quick_controls_snap,
            qc_section: self.qc_section,
            audio_dropdown_open: self.audio_dropdown_open,
            docked_notch: self.docked_notch,
            canvas_w: CANVAS_W_DIP,
        };

        self.renderer.begin_draw();
        let (bounds, hits) = render_island(&self.renderer, &ctx);
        let lost = if immediate_present {
            self.renderer.end_draw_immediate()
        } else {
            self.renderer.end_draw()
        };

        self.island_bounds = bounds;
        self.hits = hits;

        if lost {
            self.recover_d2d_target();
            return;
        }

        if self.is_equalizer_visible(media.has_session, media.is_playing, show_peek) {
            self.start_anim();
        }
    }

    fn handle_click(&mut self, x: f32, y: f32) {
        let b = self.island_bounds;
        let pad_bottom = if !self.expanded && self.docked_notch { 8.0 } else { 0.0 };
        if x < b.left - 4.0 || x > b.right + 4.0 || y < b.top || y > b.bottom + pad_bottom {
            return;
        }
        if !self.expanded {
            let peek_active = self
                .peek_until
                .map(|t| Instant::now() < t)
                .unwrap_or(false);
            if peek_active && self.cfg.is_tab_enabled(IslandTab::Notifications) {
                self.active_tab = IslandTab::Notifications;
                self.peek_until = None;
            } else if self.cfg.smart_default_tab {
                let has_media = self
                    .providers
                    .media
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .has_session;
                self.active_tab = self.cfg.resolve_default_tab(has_media);
            }
            self.notch_hovered = false;
            self.expanded = true;
            self.sync_targets();
            return;
        }

        let hit = self.hits.iter().rev().find(|h| h.contains(x, y)).cloned();
        let Some(hit) = hit else {
            if self.audio_dropdown_open {
                self.audio_dropdown_open = false;
                self.dirty = true;
            }
            return;
        };

        match hit.action {
            UiAction::SelectTab(tab) => {
                self.audio_dropdown_open = false;
                if tab != self.active_tab {
                    let mut visible_tabs = self.cfg.enabled_tabs.clone();
                    if !visible_tabs.contains(&IslandTab::ControlCenter) {
                        visible_tabs.push(IslandTab::ControlCenter);
                    }
                    let old_idx = visible_tabs
                        .iter()
                        .position(|t| *t == self.active_tab)
                        .unwrap_or(0);
                    let new_idx = visible_tabs
                        .iter()
                        .position(|t| *t == tab)
                        .unwrap_or(0);
                    let dir = if new_idx >= old_idx { 1.0 } else { -1.0 };
                    self.active_tab = tab;
                    self.anim.trigger_tab_switch(dir);
                    self.start_anim();
                }
            }
            UiAction::OpenSettings => self.open_settings(),
            UiAction::HideIsland => {
                self.manually_hidden = true;
                self.expanded = false;
                self.audio_dropdown_open = false;
                self.last_hovered_hit = None;
                self.docked_notch = false;
                self.notch_hovered = false;
                self.hover_enter_since = None;
                self.hover_leave_since = None;
                self.sync_targets();
            }
            UiAction::DockToNotch => {
                self.docked_notch = true;
                self.cfg.display_mode = DisplayMode::TeardropNotch;
                let _ = self.cfg.save();
                self.notch_hovered = false;
                self.expanded = false;
                self.hover_enter_since = None;
                self.hover_leave_since = None;
                self.sync_targets();
            }
            UiAction::RestoreFromNotch => {
                self.docked_notch = false;
                if self.cfg.display_mode == DisplayMode::TeardropNotch {
                    self.cfg.display_mode = DisplayMode::AlwaysPill;
                    let _ = self.cfg.save();
                }
                self.notch_hovered = false;
                self.hover_enter_since = None;
                self.hover_leave_since = None;
                self.sync_targets();
            }
            UiAction::MediaPlayPause => {
                let _ = self.providers.media_tx.send(MediaCommand::TogglePlayPause);
            }
            UiAction::MediaNext => {
                let _ = self.providers.media_tx.send(MediaCommand::Next);
            }
            UiAction::MediaPrev => {
                let _ = self.providers.media_tx.send(MediaCommand::Previous);
            }
            UiAction::MediaSeekBack10 => {
                let _ = self.providers.media_tx.send(MediaCommand::SeekRelative(-10.0));
            }
            UiAction::MediaSeekFwd10 => {
                let _ = self.providers.media_tx.send(MediaCommand::SeekRelative(10.0));
            }
            UiAction::MediaSeekBar { left, width } => {
                let ratio = ((x - left) / width.max(1.0)).clamp(0.0, 1.0) as f64;
                let dur = self
                    .providers
                    .media
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .duration_secs;
                if dur > 0.1 {
                    let _ = self
                        .providers
                        .media_tx
                        .send(MediaCommand::SeekTo(ratio * dur));
                }
                self.dragging = Some(ActiveDrag::MediaSeek { left, width });
                unsafe {
                    SetCapture(self.hwnd);
                }
            }
            UiAction::MediaSeekToSecs(secs) => {
                self.lyrics_manual_scroll_until = None;
                let _ = self.providers.media_tx.send(MediaCommand::SeekTo(secs));
                let active_idx = self
                    .providers
                    .lyrics
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .active_index(secs);
                if let Some(idx) = active_idx {
                    self.anim.lyrics_scroll.set_target(idx as f32);
                    self.start_anim();
                }
            }
            UiAction::MediaToggleLyrics => {
                self.lyrics_mode = !self.lyrics_mode;
                self.anim
                    .lyrics_morph
                    .set_target(if self.lyrics_mode { 1.0 } else { 0.0 });
                if self.lyrics_mode {
                    self.sync_lyrics_request(false);
                    let live_pos = self
                        .providers
                        .media
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .live_position_secs();
                    if let Some(idx) = self
                        .providers
                        .lyrics
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .active_index(live_pos)
                    {
                        self.anim.lyrics_scroll.snap(idx as f32);
                    }
                }
                self.start_anim();
            }
            UiAction::MediaLyricsRetry => {
                self.sync_lyrics_request(true);
                self.dirty = true;
            }
            UiAction::CalendarPrevMonth => {
                let (ny, nm) = shift_month(self.cal_year, self.cal_month, -1);
                self.cal_year = ny;
                self.cal_month = nm;
                self.dirty = true;
            }
            UiAction::CalendarNextMonth => {
                let (ny, nm) = shift_month(self.cal_year, self.cal_month, 1);
                self.cal_year = ny;
                self.cal_month = nm;
                self.dirty = true;
            }
            UiAction::CalendarToday => {
                let today = Local::now().date_naive();
                self.cal_year = today.year();
                self.cal_month = today.month();
                self.dirty = true;
            }
            UiAction::NotificationDismiss(id) => {
                self.providers.dismiss_notification(id);
                self.dirty = true;
            }
            UiAction::NotificationsClear => {
                self.providers.clear_notifications();
                self.notif_scroll = 0;
                self.peek_until = None;
                self.dirty = true;
            }
            UiAction::PluginSelect(idx) => {
                self.plugins.active_index = idx;
                self.dirty = true;
            }
            UiAction::PluginStep(delta) => {
                let enabled = self.plugins.enabled_plugins();
                if !enabled.is_empty() {
                    let cur = enabled
                        .iter()
                        .position(|(idx, _)| *idx == self.plugins.active_index)
                        .unwrap_or(0) as isize;
                    let next = (cur + delta as isize).rem_euclid(enabled.len() as isize) as usize;
                    self.plugins.active_index = enabled[next].0;
                    self.dirty = true;
                }
            }
            UiAction::PluginAction {
                plugin_id,
                action_id,
            } => {
                if self.plugins.dispatch_action(&plugin_id, &action_id) {
                    self.dirty = true;
                }
            }
            UiAction::AudioSetVolume { left, width } => {
                let ratio = ((x - left) / width.max(1.0)).clamp(0.0, 1.0);
                self.plugins
                    .audio
                    .send(providers::audio::AudioCommand::SetMasterVolume(ratio));
                self.dragging = Some(ActiveDrag::Volume { left, width });
                unsafe {
                    SetCapture(self.hwnd);
                }
                self.dirty = true;
            }
            UiAction::AudioToggleMute => {
                self.audio_dropdown_open = false;
                let cur_muted = self.plugins.audio.snapshot().master_muted;
                self.anim.vol_mute_anim.set_target(if cur_muted { 0.0 } else { 1.0 });
                self.plugins
                    .audio
                    .send(providers::audio::AudioCommand::ToggleMasterMute);
                self.start_anim();
            }
            UiAction::AudioToggleDropdown => {
                self.audio_dropdown_open = !self.audio_dropdown_open;
                self.dirty = true;
            }
            UiAction::AudioSelectOutput(id) => {
                self.audio_dropdown_open = false;
                self.plugins
                    .audio
                    .send(providers::audio::AudioCommand::SetOutputDevice(id));
                self.dirty = true;
            }
            UiAction::BrightnessSet { left, width } => {
                let ratio = ((x - left) / width.max(1.0)).clamp(0.0, 1.0);
                self.quick_controls.send(
                    providers::quick_controls::QuickControlCommand::SetBrightness(ratio),
                );
                self.dragging = Some(ActiveDrag::Brightness { left, width });
                unsafe {
                    SetCapture(self.hwnd);
                }
                self.dirty = true;
            }
            UiAction::QuickToggleWifi => {
                self.quick_controls
                    .send(providers::quick_controls::QuickControlCommand::ToggleWifi);
                self.dirty = true;
            }
            UiAction::QuickToggleBluetooth => {
                self.quick_controls
                    .send(providers::quick_controls::QuickControlCommand::ToggleBluetooth);
                self.dirty = true;
            }
            UiAction::QuickOpenMsSettings(uri) => {
                self.quick_controls
                    .send(providers::quick_controls::QuickControlCommand::OpenMsSettings(uri));
            }
            UiAction::QuickToggleLiveCaptions => {
                self.quick_controls
                    .send(providers::quick_controls::QuickControlCommand::ToggleLiveCaptions);
                self.dirty = true;
            }
            UiAction::QuickSetSection(sec) => {
                self.audio_dropdown_open = false;
                self.qc_section = sec % 5;
                self.dirty = true;
            }
            UiAction::QuickToggleMicMute => {
                let cur_muted = self.plugins.audio.snapshot().mic_muted;
                self.anim.mic_mute_anim.set_target(if cur_muted { 0.0 } else { 1.0 });
                self.plugins
                    .audio
                    .send(providers::audio::AudioCommand::ToggleMicMute);
                self.start_anim();
            }
            UiAction::QuickToggleColorMode => {
                self.cfg.color_mode = match self.cfg.color_mode {
                    config::theme::ColorMode::Dark => config::theme::ColorMode::Light,
                    config::theme::ColorMode::Light => config::theme::ColorMode::Dark,
                };
                self.anim.theme_dark_anim.set_target(
                    if self.cfg.color_mode == config::theme::ColorMode::Dark {
                        1.0
                    } else {
                        0.0
                    },
                );
                let _ = self.cfg.save();
                self.start_anim();
            }
            UiAction::ClipboardCopy(id) => {
                self.plugins.clipboard.copy_entry(id);
                self.dirty = true;
            }
            UiAction::ClipboardClear => {
                self.plugins.clipboard.clear_unpinned();
                self.dirty = true;
            }
            UiAction::PingSetTarget(id) => {
                self.plugins.ping.set_target(&id);
                self.dirty = true;
            }
            UiAction::PingToggleRun => {
                self.plugins.ping.toggle_running();
                self.dirty = true;
            }
            UiAction::TimerToggleRun => {
                self.plugins.timer.toggle_run();
                self.dirty = true;
            }
            UiAction::TimerReset => {
                self.plugins.timer.reset();
                self.dirty = true;
            }
            UiAction::TimerPreset(mins) => {
                self.plugins.timer.set_preset_mins(mins);
                self.dirty = true;
            }
            UiAction::TimerSetMode(sw) => {
                self.plugins.timer.set_mode(sw);
                self.dirty = true;
            }
            UiAction::ColorCopyHex => {
                self.plugins.colorpicker.copy_hex();
                self.dirty = true;
            }
            UiAction::ColorCopyRgb => {
                self.plugins.colorpicker.copy_rgb();
                self.dirty = true;
            }
            UiAction::ColorSelectHistory(idx) => {
                self.plugins.colorpicker.select_history(idx);
                self.dirty = true;
            }
            UiAction::PickScreenColor => {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                std::thread::sleep(Duration::from_millis(60));
                let picked = providers::colorpicker::pick_screen_color_interactive();
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
                self.ensure_topmost();
                if let Some((r, g, b)) = picked {
                    self.plugins.colorpicker.record_rgb(r, g, b);
                    self.active_tab = IslandTab::ControlCenter;
                    self.qc_section = 4;
                }
                self.expanded = true;
                self.hover_leave_since = None;
                self.sync_targets();
                self.dirty = true;
            }
            UiAction::PluginReload => {
                self.plugins.peripherals.request_refresh();
                self.plugins.fixtures.request_refresh();
                self.plugins.markets.request_refresh();
                self.plugins.reload(&self.cfg.disabled_plugins, &self.cfg.plugin_order);
                self.dirty = true;
            }
            UiAction::PluginOpenFolder => {
                let dir = PluginManager::primary_plugins_dir();
                let _ = std::process::Command::new("explorer").arg(dir).spawn();
            }
            UiAction::ScreenshotFull => {
                self.perform_screenshot(false);
            }
            UiAction::ScreenshotRegion => {
                self.perform_screenshot(true);
            }
            UiAction::ScreenshotSetDelay(secs) => {
                self.cfg.screenshot_delay_secs = secs;
                let _ = self.cfg.save();
                self.dirty = true;
            }
            UiAction::ScreenshotCopy => {
                if let Some(last) = &self.screenshot_last {
                    if providers::screenshot::copy_to_clipboard(&last.image) {
                        self.screenshot_copied_until =
                            Some(Instant::now() + Duration::from_secs(2));
                        self.dirty = true;
                    }
                }
            }
            UiAction::ScreenshotOpenFile => {
                if let Some(path) = self
                    .screenshot_last
                    .as_ref()
                    .and_then(|s| s.saved_path.as_ref())
                {
                    let target = HSTRING::from(path.to_string_lossy().as_ref());
                    unsafe {
                        ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOWNORMAL);
                    }
                }
            }
            UiAction::ScreenshotOpenFolder => {
                let dir = providers::screenshot::screenshots_dir();
                let target = HSTRING::from(dir.to_string_lossy().as_ref());
                unsafe {
                    ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOWNORMAL);
                }
            }
            UiAction::ScreenshotToggleAutoCopy => {
                self.cfg.screenshot_auto_copy = !self.cfg.screenshot_auto_copy;
                let _ = self.cfg.save();
                self.dirty = true;
            }
        }
    }

    fn perform_screenshot(&mut self, region: bool) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        let delay_ms = 80u64 + (self.cfg.screenshot_delay_secs as u64) * 1000;
        std::thread::sleep(Duration::from_millis(delay_ms));

        let captured = if region {
            if let Some((vimg, vx, vy)) = providers::screenshot::capture_virtual_screen() {
                if let Some((x, y, w, h)) =
                    providers::screenshot::select_region_interactive(&vimg, vx, vy)
                {
                    vimg.crop(x, y, w, h)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            let mon = self.active_monitor_rect();
            providers::screenshot::capture_monitor(mon)
        };

        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        self.ensure_topmost();

        if let Some(img) = captured {
            let saved_path = providers::screenshot::save_png(&img);
            let copied = if self.cfg.screenshot_auto_copy {
                providers::screenshot::copy_to_clipboard(&img)
            } else {
                false
            };
            self.screenshot_preview =
                self.renderer
                    .create_bitmap_from_bgra(img.width, img.height, &img.bgra);
            self.screenshot_last = Some(providers::screenshot::ScreenshotResult {
                image: img,
                saved_path,
                copied,
                timestamp: Local::now().format("%H:%M:%S").to_string(),
            });
            if copied {
                self.screenshot_copied_until = Some(Instant::now() + Duration::from_secs(2));
            }
            self.active_tab = IslandTab::Screenshot;
            self.expanded = true;
            self.hover_leave_since = None;
            self.sync_targets();
            self.dirty = true;
        }
    }

    fn handle_wheel(&mut self, delta: i32) {
        if !self.expanded {
            return;
        }
        self.wheel_accum += delta;
        let step = if self.wheel_accum >= 120 {
            self.wheel_accum = 0;
            -1 // scroll up -> previous tab / previous month
        } else if self.wheel_accum <= -120 {
            self.wheel_accum = 0;
            1 // scroll down -> next tab / next month
        } else {
            return;
        };

        // If on Calendar or Notifications tab and cursor is below top nav bar, scroll inner view
        let in_body = self
            .hover_pos
            .map(|(_, y)| y > self.island_bounds.top + 52.0)
            .unwrap_or(false);

        if in_body && self.active_tab == IslandTab::Media && self.lyrics_mode {
            let line_count = self
                .providers
                .lyrics
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .lines
                .len();
            if line_count > 1 {
                let next = (self.anim.lyrics_scroll.target + step as f32 * 1.5)
                    .clamp(0.0, (line_count - 1) as f32);
                self.anim.lyrics_scroll.set_target(next);
                self.lyrics_manual_scroll_until = Some(Instant::now() + Duration::from_secs(4));
                self.start_anim();
            }
            return;
        }

        if in_body && self.active_tab == IslandTab::Calendar {
            let (ny, nm) = shift_month(self.cal_year, self.cal_month, step);
            self.cal_year = ny;
            self.cal_month = nm;
            self.dirty = true;
            return;
        }

        if in_body && self.active_tab == IslandTab::Notifications {
            let total = self
                .providers
                .notifications
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .items
                .len();
            let max_scroll = total.saturating_sub(2);
            self.notif_scroll = (self.notif_scroll as isize + step as isize)
                .clamp(0, max_scroll as isize) as usize;
            self.dirty = true;
            return;
        }

        if in_body && self.active_tab == IslandTab::Plugins {
            let active_wheel = self
                .plugins
                .enabled_plugins()
                .into_iter()
                .find(|(idx, _)| *idx == self.plugins.active_index)
                .or_else(|| self.plugins.enabled_plugins().into_iter().next())
                .and_then(|(_, p)| {
                    if p.tree.nodes.iter().any(|n| {
                        matches!(
                            n,
                            plugins::ui::PluginNode::MatchCards { .. }
                                | plugins::ui::PluginNode::ListCards { .. }
                        )
                    }) {
                        Some((p.manifest.id.clone(), if step < 0 { "prev" } else { "next" }))
                    } else if p
                        .tree
                        .nodes
                        .iter()
                        .any(|n| matches!(n, plugins::ui::PluginNode::AudioPanel { .. }))
                    {
                        Some((
                            p.manifest.id.clone(),
                            if step < 0 { "vol_up" } else { "vol_down" },
                        ))
                    } else {
                        None
                    }
                });

            if let Some((pid, action)) = active_wheel {
                if self.plugins.dispatch_action(&pid, action) {
                    self.dirty = true;
                }
                return;
            }
        }

        // Scroll smoothly through all visible top-bar menus (including Control Center ⚙)
        let mut tabs = self.cfg.enabled_tabs.clone();
        if !tabs.contains(&IslandTab::ControlCenter) {
            tabs.push(IslandTab::ControlCenter);
        }
        if tabs.len() <= 1 {
            return;
        }
        let cur_idx = tabs
            .iter()
            .position(|t| *t == self.active_tab)
            .unwrap_or(0) as isize;
        let next_idx = (cur_idx + step as isize).rem_euclid(tabs.len() as isize) as usize;
        self.active_tab = tabs[next_idx];
        self.anim.trigger_tab_switch(if step > 0 { 1.0 } else { -1.0 });
        self.start_anim();
    }

    fn open_settings(&mut self) {
        if let Some(shwnd) = self.settings_hwnd {
            unsafe {
                if IsWindow(shwnd).as_bool() {
                    if IsIconic(shwnd).as_bool() {
                        let _ = ShowWindow(shwnd, SW_RESTORE);
                    } else {
                        let _ = ShowWindow(shwnd, SW_SHOW);
                    }
                    let fg = GetForegroundWindow();
                    let fg_tid = if !fg.0.is_null() {
                        GetWindowThreadProcessId(fg, None)
                    } else {
                        0
                    };
                    let cur_tid = GetCurrentThreadId();
                    let attached = fg_tid != 0 && fg_tid != cur_tid
                        && AttachThreadInput(cur_tid, fg_tid, true).as_bool();

                    let _ = SetWindowPos(
                        shwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE,
                    );
                    let _ = SetWindowPos(
                        shwnd,
                        HWND_NOTOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE,
                    );
                    let _ = BringWindowToTop(shwnd);
                    let _ = SetForegroundWindow(shwnd);

                    if attached {
                        let _ = AttachThreadInput(cur_tid, fg_tid, false);
                    }
                    return;
                }
            }
            self.settings_hwnd = None;
        }
        let hwnd_raw = self.hwnd.0 as isize;
        let pending = self.pending_settings.clone();
        let mon_count = self.monitors.len();
        let shwnd = open_settings_window(
            self.cfg.clone(),
            &self.plugins,
            self.updater.clone(),
            mon_count,
            Box::new(move |data| {
                *pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(data);
                unsafe {
                    let _ = PostMessageW(
                        HWND(hwnd_raw as *mut _),
                        WM_APP_SETTINGS_UPDATE,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }),
        );
        self.settings_hwnd = shwnd;
    }

    fn apply_settings_update(&mut self) {
        let Some(data) = self
            .pending_settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        else {
            return;
        };
        if data.closed {
            self.settings_hwnd = None;
        }
        let old_lang = self.cfg.language.clone();
        let old_mon = self.cfg.monitor_index;
        self.cfg = data.cfg;
        self.anim.theme_dark_anim.set_target(
            if self.cfg.color_mode == config::theme::ColorMode::Dark {
                1.0
            } else {
                0.0
            },
        );
        if self.cfg.language != old_lang {
            self.i18n = I18n::load(&self.cfg.language);
        }
        let tab_allowed = self.cfg.enabled_tabs.contains(&self.active_tab)
            || self.active_tab == IslandTab::ControlCenter;
        if !tab_allowed {
            let has_media = self
                .providers
                .media
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .has_session;
            self.active_tab = self.cfg.resolve_default_tab(has_media);
        }
        if self.cfg.monitor_index != old_mon {
            self.reposition_to_monitor();
        }
        if data.reload_plugins {
            self.plugins.reload(&self.cfg.disabled_plugins, &self.cfg.plugin_order);
        }
        self.providers.update_media_filter(
            self.cfg.media_filter_social,
            self.cfg.media_ignore_browsers,
        );
        self.plugins.peripherals.update_flags(
            self.cfg.peripherals_enabled,
            self.cfg.peripherals_mouse,
            self.cfg.peripherals_headset,
            self.cfg.peripherals_keyboard,
        );
        self.plugins.force_tick_plugin("battery-devices");
        if data.weather_city_changed {
            self.providers.update_weather_city(&self.cfg.weather_city);
        }
        self.docked_notch = self.cfg.display_mode == DisplayMode::TeardropNotch;
        if !self.docked_notch {
            self.notch_hovered = false;
        }
        self.sync_targets();
        self.dirty = true;
    }
}

unsafe extern "system" fn island_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *ptr;

    match msg {
        WM_TIMER => {
            if wparam.0 == TIMER_POLL {
                state.poll_tick();
            }
            LRESULT(0)
        }
        WM_APP_REDRAW => {
            state.dirty = true;
            LRESULT(0)
        }
        WM_APP_SETTINGS_UPDATE => {
            state.apply_settings_update();
            LRESULT(0)
        }
        WM_APP_FIXTURES_READY => {
            for (url, bytes) in state.plugins.fixtures.copy_new_logos(&state.team_logos) {
                if let Some(bmp) = state.renderer.decode_bitmap(&bytes) {
                    state.team_logos.insert(url, bmp);
                }
            }
            state.plugins.force_tick_plugin("match-fixtures");
            state.dirty = true;
            LRESULT(0)
        }
        WM_APP_SHOW_INSTANCE => {
            state.manually_hidden = false;
            state.docked_notch = false;
            state.notch_hovered = false;
            state.ensure_topmost();
            state.anim.theme_dark_anim.snap(if state.cfg.color_mode == config::theme::ColorMode::Dark { 1.0 } else { 0.0 });
        {
            let a = state.plugins.audio.snapshot();
            state.anim.mic_mute_anim.snap(if a.mic_muted { 1.0 } else { 0.0 });
            state.anim.vol_mute_anim.snap(if a.master_muted { 1.0 } else { 0.0 });
        }
        state.sync_targets();
            state.dirty = true;
            LRESULT(0)
        }
        WM_APP_PLUGINS_READY => {
            if state.expanded && state.active_tab == IslandTab::Plugins {
                state.plugins.force_tick_active();
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_APP_QC_DATA => {
            if state.expanded
                && matches!(
                    state.active_tab,
                    IslandTab::ControlCenter | IslandTab::Media
                )
            {
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_APP_UPDATER_EVENT => {
            if let providers::updater::UpdateState::ReadyToRestart { new_exe_path } =
                state.updater.snapshot()
            {
                // Release single-instance mutex so the newly installed version starts cleanly
                state.single_instance = None;
                state.tray = None;
                let _ = std::process::Command::new(&new_exe_path).spawn();
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            state.reposition_to_monitor();
            state.dirty = true;
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32 / state.dpi_scale;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / state.dpi_scale;
            state.hover_pos = Some((x, y));
            if let Some(drag) = state.dragging {
                match drag {
                    ActiveDrag::Volume { left, width } => {
                        let ratio = ((x - left) / width.max(1.0)).clamp(0.0, 1.0);
                        state
                            .plugins
                            .audio
                            .send(providers::audio::AudioCommand::SetMasterVolume(ratio));
                    }
                    ActiveDrag::Brightness { left, width } => {
                        let ratio = ((x - left) / width.max(1.0)).clamp(0.0, 1.0);
                        state.quick_controls.send(
                            providers::quick_controls::QuickControlCommand::SetBrightness(ratio),
                        );
                    }
                    ActiveDrag::MediaSeek { left, width } => {
                        let ratio = ((x - left) / width.max(1.0)).clamp(0.0, 1.0) as f64;
                        let dur = state
                            .providers
                            .media
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .duration_secs;
                        if dur > 0.5 {
                            let _ = state
                                .providers
                                .media_tx
                                .send(MediaCommand::SeekTo(dur * ratio));
                        }
                    }
                }
                state.dirty = true;
            } else if !state.anim_active {
                // Only redraw when the hovered hitbox actually changes (prevents 1000Hz gaming mouse GPU spikes!)
                let cur_hit = state.hits.iter().rposition(|h| h.contains(x, y));
                if cur_hit != state.last_hovered_hit {
                    state.last_hovered_hit = cur_hit;
                    state.dirty = true;
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32 / state.dpi_scale;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / state.dpi_scale;
            state.handle_click(x, y);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if state.dragging.is_some() {
                state.dragging = None;
                let _ = ReleaseCapture();
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            state.dragging = None;
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mon = state.active_monitor_rect();
            let phys_w = (CANVAS_W_DIP * state.dpi_scale).round() as i32;
            let win_left = mon.left + ((mon.right - mon.left) - phys_w) / 2;
            let lx = (sx - win_left) as f32 / state.dpi_scale;
            let ly = (sy - mon.top) as f32 / state.dpi_scale;
            state.hover_pos = Some((lx, ly));
            state.handle_wheel(delta);
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            if lparam.0 as u32 == WM_RBUTTONUP {
                if let Some(tray) = &state.tray {
                    tray.show_menu(&state.i18n);
                }
            } else if lparam.0 as u32 == WM_LBUTTONDOWN {
                state.open_settings();
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            match cmd {
                CMD_TRAY_SETTINGS => state.open_settings(),
                CMD_TRAY_TOGGLE => {
                    state.manually_hidden = !state.manually_hidden;
                    if !state.manually_hidden {
                        state.docked_notch = false;
                        state.notch_hovered = false;
                    }
                    state.anim.theme_dark_anim.snap(if state.cfg.color_mode == config::theme::ColorMode::Dark { 1.0 } else { 0.0 });
        {
            let a = state.plugins.audio.snapshot();
            state.anim.mic_mute_anim.snap(if a.mic_muted { 1.0 } else { 0.0 });
            state.anim.vol_mute_anim.snap(if a.master_muted { 1.0 } else { 0.0 });
        }
        state.sync_targets();
                }
                CMD_TRAY_RELOAD_PLUGINS => {
                    state.plugins.reload(&state.cfg.disabled_plugins, &state.cfg.plugin_order);
                    state.dirty = true;
                }
                CMD_TRAY_EXIT => {
                    PostQuitMessage(0);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let _ = ValidateRect(hwnd, None);
            state.dirty = true;
            LRESULT(0)
        }
        WM_DESTROY => {
            state.tray = None;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn is_rect_covering_monitor(wrect: RECT, mon: RECT) -> bool {
    let tol = 2;
    wrect.left <= mon.left + tol
        && wrect.top <= mon.top + tol
        && wrect.right >= mon.right - tol
        && wrect.bottom >= mon.bottom - tol
        && (wrect.right - wrect.left) >= (mon.right - mon.left) - tol * 2
        && (wrect.bottom - wrect.top) >= (mon.bottom - mon.top) - tol * 2
}

#[cfg(test)]
mod occlusion_tests {
    use super::*;

    #[test]
    fn rect_covering_monitor_handles_stretched_and_borderless_games() {
        let mon_1080 = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let cs2_stretched_mon = RECT {
            left: 0,
            top: 0,
            right: 1280,
            bottom: 960,
        };
        // Exact fullscreen & 1px borderless tolerance
        assert!(is_rect_covering_monitor(mon_1080, mon_1080));
        assert!(is_rect_covering_monitor(
            RECT {
                left: 1,
                top: 0,
                right: 1919,
                bottom: 1080
            },
            mon_1080
        ));
        // CS2 4:3 stretched monitor after resolution switch
        assert!(is_rect_covering_monitor(cs2_stretched_mon, cs2_stretched_mon));
        // Normal maximized window leaving taskbar visible should NOT be treated as fullscreen
        assert!(!is_rect_covering_monitor(
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040
            },
            mon_1080
        ));
    }
}

#![windows_subsystem = "windows"]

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
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, ValidateRect, HDC, HMONITOR,
    MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, ShellExecuteW, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClassNameW, GetCursorPos,
    GetForegroundWindow, GetMessageW, GetWindowLongPtrW, GetWindowRect, IsZoomed, LoadCursorW,
    PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, SetWindowLongW, SetWindowPos, ShowWindow, TranslateMessage, CS_HREDRAW,
    CS_VREDRAW, GWL_EXSTYLE, GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, MSG, PM_REMOVE,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE,
    SW_SHOWNOACTIVATE, SW_SHOWNORMAL, WM_APP, WM_COMMAND, WM_DESTROY, WM_LBUTTONDOWN,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_QUIT, WM_RBUTTONUP, WM_TIMER, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

const ISLAND_CLASS: PCWSTR = w!("DynamicIslandOverlayWindow");
const TIMER_POLL: usize = 2;
const WM_APP_REDRAW: u32 = WM_APP + 1;
const WM_APP_SETTINGS_UPDATE: u32 = WM_APP + 2;
const WM_APP_FIXTURES_READY: u32 = WM_APP + 3;

const CANVAS_W_DIP: f32 = 660.0;
const CANVAS_H_DIP: f32 = 380.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowOcclusion {
    None,
    Maximized,
    Fullscreen,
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
    anim: IslandAnimator,
    anim_active: bool,
    dirty: bool,
    last_frame: Instant,
    last_sec_tick: Instant,

    expanded: bool,
    manually_hidden: bool,
    occlusion: WindowOcclusion,
    occlusion_tick_div: u8,
    click_through: bool,
    hover_enter_since: Option<Instant>,
    hover_leave_since: Option<Instant>,
    hover_pos: Option<(f32, f32)>,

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
        let fixtures = providers::fixtures::FixturesHandle::start(Some(notify_fixtures));
        let mut plugins = PluginManager::new(peripherals, fixtures);
        plugins.reload(&cfg.disabled_plugins);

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
            anim,
            anim_active: false,
            dirty: false,
            last_frame: Instant::now(),
            last_sec_tick: Instant::now(),
            expanded: false,
            manually_hidden: false,
            occlusion: WindowOcclusion::None,
            occlusion_tick_div: 0,
            click_through: true,
            hover_enter_since: None,
            hover_leave_since: None,
            hover_pos: None,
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
            tray: Some(tray),
            settings_hwnd: None,
            pending_settings: Arc::new(Mutex::new(None)),
        });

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
    fn reposition_to_monitor(&mut self) {
        self.monitors = enumerate_monitors();
        let mon = self.monitors[self.cfg.monitor_index.min(self.monitors.len() - 1)];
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

            // 2. Inspect foreground window on the island's monitor (YouTube fullscreen, Brave/Chrome maximized, etc.)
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

            let target_mon = self.monitors[self.cfg.monitor_index.min(self.monitors.len() - 1)];
            let fg_mon_handle = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(fg_mon_handle, &mut mi).as_bool() {
                return WindowOcclusion::None;
            }
            if mi.rcMonitor != target_mon {
                return WindowOcclusion::None;
            }

            let mut wrect = RECT::default();
            if GetWindowRect(fg, &mut wrect).is_err() {
                return WindowOcclusion::None;
            }

            // Borderless / HTML5 fullscreen (YouTube fullscreen in Brave/Chrome, VLC, F11, borderless games)
            if self.cfg.hide_in_fullscreen
                && wrect.left <= target_mon.left
                && wrect.top <= target_mon.top
                && wrect.right >= target_mon.right
                && wrect.bottom >= target_mon.bottom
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
        let peek_active = self
            .peek_until
            .map(|t| Instant::now() < t)
            .unwrap_or(false);

        let hidden = self.manually_hidden
            || self.is_fullscreen_blocked()
            || (!self.expanded && !peek_active && self.is_effectively_autohide());

        if hidden {
            self.anim.visibility.set_target(0.0);
            self.anim.expand.set_target(0.0);
            self.anim.width.set_target(self.cfg.pill_width * 0.7);
            self.anim.height.set_target(12.0);
            self.anim.radius.set_target(6.0);
        } else if self.expanded {
            self.ensure_topmost();
            self.anim.visibility.set_target(1.0);
            self.anim.expand.set_target(1.0);
            self.anim.width.set_target(self.cfg.panel_width);
            self.anim.height.set_target(self.cfg.panel_height);
            self.anim.radius.set_target(self.cfg.panel_corner_radius);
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
        }
        self.anim.y_offset.set_target(self.cfg.top_offset);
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
                    self.hover_enter_since = None;
                    self.hover_leave_since = None;
                }
                self.sync_targets();
            }
            if self.expanded && !self.is_fullscreen_blocked() {
                self.ensure_topmost();
            }
        }

        // 1. Check notification peek arrival
        {
            let notif = self.providers.notifications.lock().unwrap();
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

        // 2. Top-center mouse hover detection (zero global hook needed!)
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt).is_ok() } {
            let mon = self.monitors[self.cfg.monitor_index.min(self.monitors.len() - 1)];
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
            self.set_click_through(!in_island_exact);

            if !self.manually_hidden && !self.is_fullscreen_blocked() {
                if !self.expanded {
                    if in_island_exact || in_top_edge {
                        let since = *self.hover_enter_since.get_or_insert(now);
                        if now.duration_since(since)
                            >= Duration::from_millis(self.cfg.hover_open_delay_ms as u64)
                        {
                            if self.cfg.smart_default_tab {
                                let has_media = self.providers.media.lock().unwrap().has_session;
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
                        self.hover_leave_since = None;
                        self.hover_pos = None;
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
            if self.plugins.tick() {
                needs_redraw = true;
            }
            if visible {
                let now_local = Local::now();
                let time_str = if self.cfg.show_seconds {
                    now_local.format("%H:%M:%S").to_string()
                } else {
                    now_local.format("%H:%M").to_string()
                };
                if self.anim.update_clock(time_str, self.cfg.smooth_metrics) {
                    trigger_anim = true;
                }
                needs_redraw = true; // Keep live clock accurate
            }
            if trigger_anim {
                self.start_anim();
            } else if needs_redraw && !self.anim_active {
                self.dirty = true;
            }
        }

        // 4. Synced lyrics / Turkish subtitles live line tracking (20ms cadence when visible)
        if self.expanded && self.active_tab == IslandTab::Media && self.lyrics_mode {
            self.sync_lyrics_request(false);
            let manual_scrolling = self
                .lyrics_manual_scroll_until
                .map(|t| now < t)
                .unwrap_or(false);
            if !manual_scrolling {
                let (has_session, live_pos) = {
                    let m = self.providers.media.lock().unwrap();
                    (m.has_session, m.live_position_secs())
                };
                if has_session {
                    let active_idx = {
                        let l = self.providers.lyrics.lock().unwrap();
                        l.active_index(live_pos)
                    };
                    if let Some(idx) = active_idx {
                        let target = idx as f32;
                        if (self.anim.lyrics_scroll.target - target).abs() > 0.01 {
                            self.anim.lyrics_scroll.set_target(target);
                            self.start_anim();
                        }
                    }
                }
            }
        }
    }

    fn sync_lyrics_request(&mut self, force_retry: bool) {
        if !self.lyrics_mode {
            return;
        }
        let (has_session, title, artist, source_app, duration_secs) = {
            let m = self.providers.media.lock().unwrap();
            (
                m.has_session,
                m.title.clone(),
                m.artist.clone(),
                m.source_app.clone(),
                m.duration_secs,
            )
        };
        if !has_session {
            return;
        }
        let key = format!("{title}|{artist}|{source_app}");
        if force_retry || key != self.last_lyrics_track_key {
            self.last_lyrics_track_key = key.clone();
            self.anim.lyrics_scroll.snap(0.0);
            let _ = self.providers.lyrics_tx.send(providers::lyrics::LyricsRequest {
                track_key: key,
                title,
                artist,
                source_app,
                duration_secs,
                force_retry,
            });
        }
    }

    fn anim_tick(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;

        let eq_active = {
            let m = self.providers.media.lock().unwrap();
            m.has_session && m.is_playing && !self.expanded && self.anim.visibility.value > 0.1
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
            let guard = self.providers.media.lock().unwrap();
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
                .as_deref()
                .and_then(|bytes| self.renderer.decode_bitmap_with_accent(bytes))
            {
                self.cached_thumb = Some(bmp);
                self.cached_thumb_color = Some(col);
            } else {
                self.cached_thumb = None;
                self.cached_thumb_color = None;
            }
        }

        let weather = self.providers.weather.lock().unwrap().clone();
        let notifications = self.providers.notifications.lock().unwrap().clone();
        let lyrics = self.providers.lyrics.lock().unwrap().clone();

        let palette = self.cfg.palette();
        let show_peek = self
            .peek_until
            .map(|t| Instant::now() < t)
            .unwrap_or(false);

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
            canvas_w: CANVAS_W_DIP,
        };

        self.renderer.begin_draw();
        let (bounds, hits) = render_island(&self.renderer, &ctx);
        if immediate_present {
            self.renderer.end_draw_immediate();
        } else {
            self.renderer.end_draw();
        }

        self.island_bounds = bounds;
        self.hits = hits;

        if media.has_session && media.is_playing && !self.expanded && self.anim.visibility.value > 0.1 {
            self.start_anim();
        }
    }

    fn handle_click(&mut self, x: f32, y: f32) {
        let b = self.island_bounds;
        if x < b.left || x > b.right || y < b.top || y > b.bottom {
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
                let has_media = self.providers.media.lock().unwrap().has_session;
                self.active_tab = self.cfg.resolve_default_tab(has_media);
            }
            self.expanded = true;
            self.sync_targets();
            return;
        }

        let hit = self.hits.iter().find(|h| h.contains(x, y)).cloned();
        let Some(hit) = hit else {
            return;
        };

        match hit.action {
            UiAction::SelectTab(tab) => {
                if tab != self.active_tab {
                    let old_idx = self
                        .cfg
                        .enabled_tabs
                        .iter()
                        .position(|t| *t == self.active_tab)
                        .unwrap_or(0);
                    let new_idx = self
                        .cfg
                        .enabled_tabs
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
                let dur = self.providers.media.lock().unwrap().duration_secs;
                if dur > 0.1 {
                    let _ = self
                        .providers
                        .media_tx
                        .send(MediaCommand::SeekTo(ratio * dur));
                }
            }
            UiAction::MediaSeekToSecs(secs) => {
                self.lyrics_manual_scroll_until = None;
                let _ = self.providers.media_tx.send(MediaCommand::SeekTo(secs));
                let active_idx = self.providers.lyrics.lock().unwrap().active_index(secs);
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
                    let live_pos = self.providers.media.lock().unwrap().live_position_secs();
                    if let Some(idx) = self.providers.lyrics.lock().unwrap().active_index(live_pos) {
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
                self.dirty = true;
            }
            UiAction::PluginSelect(idx) => {
                self.plugins.active_index = idx;
                self.dirty = true;
            }
            UiAction::PluginAction {
                plugin_id,
                action_id,
            } => {
                if self.plugins.dispatch_action(&plugin_id, &action_id) {
                    self.dirty = true;
                }
            }
            UiAction::PluginReload => {
                self.plugins.peripherals.request_refresh();
                self.plugins.fixtures.request_refresh();
                self.plugins.reload(&self.cfg.disabled_plugins);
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
            let mon = self.monitors[self.cfg.monitor_index.min(self.monitors.len() - 1)];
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
            let line_count = self.providers.lyrics.lock().unwrap().lines.len();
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
            let total = self.providers.notifications.lock().unwrap().items.len();
            let max_scroll = total.saturating_sub(2);
            self.notif_scroll = (self.notif_scroll as isize + step as isize)
                .clamp(0, max_scroll as isize) as usize;
            self.dirty = true;
            return;
        }

        if in_body && self.active_tab == IslandTab::Plugins {
            let active_match_plugin = self
                .plugins
                .enabled_plugins()
                .into_iter()
                .find(|(idx, _)| *idx == self.plugins.active_index)
                .or_else(|| self.plugins.enabled_plugins().into_iter().next())
                .filter(|(_, p)| {
                    p.tree
                        .nodes
                        .iter()
                        .any(|n| matches!(n, plugins::ui::PluginNode::MatchCards { .. }))
                })
                .map(|(_, p)| p.manifest.id.clone());

            if let Some(pid) = active_match_plugin {
                let action = if step < 0 { "prev" } else { "next" };
                if self.plugins.dispatch_action(&pid, action) {
                    self.dirty = true;
                }
                return;
            }
        }

        // Otherwise scroll through enabled menus/tabs smoothly
        let tabs = &self.cfg.enabled_tabs;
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
                let _ = SetForegroundWindow(shwnd);
            }
            return;
        }
        let hwnd_raw = self.hwnd.0 as isize;
        let pending = self.pending_settings.clone();
        let mon_count = self.monitors.len();
        let shwnd = open_settings_window(
            self.cfg.clone(),
            &self.plugins,
            mon_count,
            Box::new(move |data| {
                *pending.lock().unwrap() = Some(data);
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
        let Some(data) = self.pending_settings.lock().unwrap().take() else {
            return;
        };
        if data.closed {
            self.settings_hwnd = None;
        }
        let old_lang = self.cfg.language.clone();
        let old_mon = self.cfg.monitor_index;
        self.cfg = data.cfg;
        if self.cfg.language != old_lang {
            self.i18n = I18n::load(&self.cfg.language);
        }
        if !self.cfg.enabled_tabs.contains(&self.active_tab) {
            let has_media = self.providers.media.lock().unwrap().has_session;
            self.active_tab = self.cfg.resolve_default_tab(has_media);
        }
        if self.cfg.monitor_index != old_mon {
            self.reposition_to_monitor();
        }
        if data.reload_plugins {
            self.plugins.reload(&self.cfg.disabled_plugins);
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
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32 / state.dpi_scale;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / state.dpi_scale;
            state.hover_pos = Some((x, y));
            if !state.anim_active {
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32 / state.dpi_scale;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / state.dpi_scale;
            state.handle_click(x, y);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mon = state.monitors[state.cfg.monitor_index.min(state.monitors.len() - 1)];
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
                    state.sync_targets();
                }
                CMD_TRAY_RELOAD_PLUGINS => {
                    state.plugins.reload(&state.cfg.disabled_plugins);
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

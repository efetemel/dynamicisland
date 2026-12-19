use std::ffi::c_void;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCSTR, PCWSTR};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Win32::Foundation::{BOOL, HANDLE, HWND, POINT};
use windows::Win32::Graphics::Gdi::{
    GetDC, MonitorFromPoint, ReleaseDC, HMONITOR, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
    VK_CONTROL, VK_LWIN,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SW_SHOWNORMAL};

#[derive(Debug, Clone)]
pub struct QuickControlsSnapshot {
    pub brightness: f32, // 0.0..=1.0
    pub brightness_is_ddc: bool,
    pub wifi_available: bool,
    pub wifi_on: bool,
    pub bluetooth_available: bool,
    pub bluetooth_on: bool,
    pub airplane_mode: bool,
    pub energy_saver: bool,
    pub live_captions_active: bool,
}

impl Default for QuickControlsSnapshot {
    fn default() -> Self {
        Self {
            brightness: 0.75,
            brightness_is_ddc: false,
            wifi_available: false,
            wifi_on: true,
            bluetooth_available: false,
            bluetooth_on: false,
            airplane_mode: false,
            energy_saver: false,
            live_captions_active: false,
        }
    }
}

pub enum QuickControlCommand {
    SetBrightness(f32),
    ToggleWifi,
    ToggleBluetooth,
    OpenMsSettings(String),
    ToggleLiveCaptions,
    Refresh,
}

#[derive(Clone)]
pub struct QuickControlsHandle {
    state: Arc<Mutex<QuickControlsSnapshot>>,
    tx: Sender<QuickControlCommand>,
    bri_tx: Sender<f32>,
}

impl QuickControlsHandle {
    pub fn start(notify_redraw: Option<Arc<dyn Fn() + Send + Sync>>) -> Self {
        let state = Arc::new(Mutex::new(QuickControlsSnapshot::default()));
        let (tx, rx) = mpsc::channel::<QuickControlCommand>();
        let (bri_tx, bri_rx) = mpsc::channel::<f32>();

        // 1. Dedicated zero-lag brightness thread (never blocked by WinRT radio polling!)
        let state_bri = state.clone();
        let notify_bri = notify_redraw.clone();
        std::thread::Builder::new()
            .name("brightness-worker".into())
            .spawn(move || {
                run_brightness_worker(bri_rx, state_bri, notify_bri);
            })
            .ok();

        // 2. Separate background worker for WinRT Radios, Power & Settings URIs
        let state_bg = state.clone();
        std::thread::Builder::new()
            .name("quick-controls-worker".into())
            .spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                run_radio_worker(rx, state_bg, notify_redraw);
            })
            .ok();

        Self { state, tx, bri_tx }
    }

    pub fn snapshot(&self) -> QuickControlsSnapshot {
        self.state.lock().unwrap().clone()
    }

    pub fn send(&self, cmd: QuickControlCommand) {
        if let QuickControlCommand::SetBrightness(v) = cmd {
            let clamped = v.clamp(0.0, 1.0);
            if let Ok(mut s) = self.state.lock() {
                s.brightness = clamped;
            }
            let _ = self.bri_tx.send(clamped);
            return;
        }
        let _ = self.tx.send(cmd);
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PhysicalMonitor {
    handle: HANDLE,
    description: [u16; 128],
}

#[repr(C)]
#[derive(Default)]
struct SystemPowerStatus {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    system_status_flag: u8, // 1 = Battery Saver On
    battery_life_time: u32,
    battery_full_life_time: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetSystemPowerStatus(lp_system_power_status: *mut SystemPowerStatus) -> BOOL;
}

#[link(name = "gdi32")]
extern "system" {
    fn SetDeviceGammaRamp(hdc: windows::Win32::Graphics::Gdi::HDC, lp_ramp: *const c_void) -> BOOL;
}

struct Dxva2Fns {
    get_num: unsafe extern "system" fn(HMONITOR, *mut u32) -> BOOL,
    get_mons: unsafe extern "system" fn(HMONITOR, u32, *mut PhysicalMonitor) -> BOOL,
    get_bri: unsafe extern "system" fn(HANDLE, *mut u32, *mut u32, *mut u32) -> BOOL,
    set_bri: unsafe extern "system" fn(HANDLE, u32) -> BOOL,
    destroy: unsafe extern "system" fn(u32, *mut PhysicalMonitor) -> BOOL,
}

impl Dxva2Fns {
    fn load() -> Option<Self> {
        unsafe {
            let hmod = LoadLibraryW(w!("dxva2.dll")).ok()?;
            let get_num =
                GetProcAddress(hmod, PCSTR(b"GetNumberOfPhysicalMonitorsFromHMONITOR\0".as_ptr()))?;
            let get_mons =
                GetProcAddress(hmod, PCSTR(b"GetPhysicalMonitorsFromHMONITOR\0".as_ptr()))?;
            let get_bri = GetProcAddress(hmod, PCSTR(b"GetMonitorBrightness\0".as_ptr()))?;
            let set_bri = GetProcAddress(hmod, PCSTR(b"SetMonitorBrightness\0".as_ptr()))?;
            let destroy = GetProcAddress(hmod, PCSTR(b"DestroyPhysicalMonitors\0".as_ptr()))?;
            Some(Self {
                get_num: std::mem::transmute(get_num),
                get_mons: std::mem::transmute(get_mons),
                get_bri: std::mem::transmute(get_bri),
                set_bri: std::mem::transmute(set_bri),
                destroy: std::mem::transmute(destroy),
            })
        }
    }
}

/// Keeps the primary physical monitor handle open so DDC/CI writes skip open/close overhead.
struct PersistentDdcMonitor<'a> {
    fns: &'a Dxva2Fns,
    mons: Vec<PhysicalMonitor>,
    min_b: u32,
    max_b: u32,
    initial_norm: f32,
}

impl<'a> PersistentDdcMonitor<'a> {
    fn open(fns: &'a Dxva2Fns) -> Option<Self> {
        unsafe {
            let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            let mut count = 0u32;
            if !(fns.get_num)(hmon, &mut count).as_bool() || count == 0 {
                return None;
            }
            let mut mons = vec![
                PhysicalMonitor {
                    handle: HANDLE::default(),
                    description: [0; 128],
                };
                count as usize
            ];
            if !(fns.get_mons)(hmon, count, mons.as_mut_ptr()).as_bool() {
                return None;
            }
            let mut min_b = 0u32;
            let mut cur_b = 0u32;
            let mut max_b = 100u32;
            let ok = (fns.get_bri)(mons[0].handle, &mut min_b, &mut cur_b, &mut max_b).as_bool();
            if ok && max_b > min_b {
                let initial_norm = ((cur_b.saturating_sub(min_b)) as f32 / (max_b - min_b) as f32)
                    .clamp(0.0, 1.0);
                Some(Self {
                    fns,
                    mons,
                    min_b,
                    max_b,
                    initial_norm,
                })
            } else {
                let _ = (fns.destroy)(count, mons.as_mut_ptr());
                None
            }
        }
    }

    fn write_norm(&self, norm: f32) -> bool {
        let target = self.min_b
            + ((self.max_b - self.min_b) as f32 * norm.clamp(0.0, 1.0)).round() as u32;
        unsafe { (self.fns.set_bri)(self.mons[0].handle, target).as_bool() }
    }
}

impl Drop for PersistentDdcMonitor<'_> {
    fn drop(&mut self) {
        if !self.mons.is_empty() {
            unsafe {
                let _ = (self.fns.destroy)(self.mons.len() as u32, self.mons.as_mut_ptr());
            }
        }
    }
}

fn apply_gamma_brightness(norm: f32) {
    // Instant (<0.2ms) smooth software brightness fallback: scales 35%..100%
    let factor = 0.35 + 0.65 * norm.clamp(0.0, 1.0);
    let mut ramp = [[0u16; 256]; 3];
    for i in 0..256 {
        let v = ((i as f32 / 255.0) * factor * 65535.0)
            .round()
            .clamp(0.0, 65535.0) as u16;
        ramp[0][i] = v;
        ramp[1][i] = v;
        ramp[2][i] = v;
    }
    unsafe {
        let hdc = GetDC(HWND::default());
        if !hdc.is_invalid() {
            let _ = SetDeviceGammaRamp(hdc, ramp.as_ptr() as *const c_void);
            ReleaseDC(HWND::default(), hdc);
        }
    }
}

fn run_brightness_worker(
    rx: Receiver<f32>,
    state: Arc<Mutex<QuickControlsSnapshot>>,
    notify: Option<Arc<dyn Fn() + Send + Sync>>,
) {
    let dxva2 = Dxva2Fns::load();
    let mut ddc = dxva2.as_ref().and_then(PersistentDdcMonitor::open);

    if let Some(ref m) = ddc {
        if let Ok(mut s) = state.lock() {
            s.brightness = m.initial_norm;
            s.brightness_is_ddc = true;
        }
        if let Some(cb) = &notify {
            cb();
        }
    }

    let mut last_written_pct: i32 = -1;

    while let Ok(first) = rx.recv() {
        // Drain all queued drag updates immediately so we ONLY write the newest target!
        let mut latest = first;
        while let Ok(next) = rx.try_recv() {
            latest = next;
        }
        let target_pct = (latest.clamp(0.0, 1.0) * 100.0).round() as i32;
        if target_pct == last_written_pct {
            continue;
        }
        last_written_pct = target_pct;

        let mut ddc_ok = false;
        if let Some(ref m) = ddc {
            ddc_ok = m.write_norm(latest);
        }
        if !ddc_ok && ddc.is_some() {
            // Handle may have been invalidated by display mode change; try reopening once
            ddc = dxva2.as_ref().and_then(PersistentDdcMonitor::open);
            if let Some(ref m) = ddc {
                ddc_ok = m.write_norm(latest);
            }
        }
        if !ddc_ok {
            apply_gamma_brightness(latest);
        }
        if let Ok(mut s) = state.lock() {
            s.brightness_is_ddc = ddc_ok;
        }
    }
}

fn open_ms_settings(uri: &str) {
    let h = HSTRING::from(uri);
    unsafe {
        let _ = ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(h.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

fn send_win_ctrl_l() {
    let make_key = |vk: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let vk_l = VIRTUAL_KEY(0x4C); // 'L'
    let inputs = [
        make_key(VK_LWIN, false),
        make_key(VK_CONTROL, false),
        make_key(vk_l, false),
        make_key(vk_l, true),
        make_key(VK_CONTROL, true),
        make_key(VK_LWIN, true),
    ];
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn query_radios() -> (bool, bool, bool, bool) {
    let mut wifi_avail = false;
    let mut wifi_on = false;
    let mut bt_avail = false;
    let mut bt_on = false;

    if let Ok(op) = Radio::GetRadiosAsync() {
        if let Ok(list) = op.get() {
            if let Ok(len) = list.Size() {
                for i in 0..len {
                    if let Ok(radio) = list.GetAt(i) {
                        if let (Ok(kind), Ok(state)) = (radio.Kind(), radio.State()) {
                            let is_on = state == RadioState::On;
                            if kind == RadioKind::WiFi {
                                wifi_avail = true;
                                wifi_on = is_on;
                            } else if kind == RadioKind::Bluetooth {
                                bt_avail = true;
                                bt_on = is_on;
                            }
                        }
                    }
                }
            }
        }
    }
    (wifi_avail, wifi_on, bt_avail, bt_on)
}

fn toggle_radio(target_kind: RadioKind, fallback_uri: &str) {
    let mut handled = false;
    if let Ok(op) = Radio::GetRadiosAsync() {
        if let Ok(list) = op.get() {
            if let Ok(len) = list.Size() {
                for i in 0..len {
                    if let Ok(radio) = list.GetAt(i) {
                        if radio.Kind().ok() == Some(target_kind) {
                            let cur = radio.State().unwrap_or(RadioState::Off);
                            let next = if cur == RadioState::On {
                                RadioState::Off
                            } else {
                                RadioState::On
                            };
                            if let Ok(set_op) = radio.SetStateAsync(next) {
                                if set_op.get().ok() == Some(RadioAccessStatus::Allowed) {
                                    handled = true;
                                }
                            }
                            break;
                        }
                    }
                }
            }
        }
    }
    if !handled {
        open_ms_settings(fallback_uri);
    }
}

fn is_energy_saver_on() -> bool {
    let mut st = SystemPowerStatus::default();
    unsafe {
        if GetSystemPowerStatus(&mut st).as_bool() {
            return st.system_status_flag == 1;
        }
    }
    false
}

fn is_live_captions_running() -> bool {
    unsafe {
        FindWindowW(w!("LiveCaptionsDesktopWindow"), PCWSTR::null())
            .map(|h| !h.is_invalid())
            .unwrap_or(false)
    }
}

fn run_radio_worker(
    rx: Receiver<QuickControlCommand>,
    state: Arc<Mutex<QuickControlsSnapshot>>,
    notify: Option<Arc<dyn Fn() + Send + Sync>>,
) {
    let mut last_poll = Instant::now();

    let refresh_radios = |state: &Arc<Mutex<QuickControlsSnapshot>>| -> bool {
        let (wifi_avail, wifi_on, bt_avail, bt_on) = query_radios();
        let energy_saver = is_energy_saver_on();
        let captions = is_live_captions_running();
        let airplane_mode = (wifi_avail || bt_avail) && !wifi_on && !bt_on;

        if let Ok(mut s) = state.lock() {
            let changed = s.wifi_available != wifi_avail
                || s.wifi_on != wifi_on
                || s.bluetooth_available != bt_avail
                || s.bluetooth_on != bt_on
                || s.airplane_mode != airplane_mode
                || s.energy_saver != energy_saver
                || s.live_captions_active != captions;
            s.wifi_available = wifi_avail;
            s.wifi_on = wifi_on;
            s.bluetooth_available = bt_avail;
            s.bluetooth_on = bt_on;
            s.airplane_mode = airplane_mode;
            s.energy_saver = energy_saver;
            s.live_captions_active = captions;
            changed
        } else {
            false
        }
    };

    if refresh_radios(&state) {
        if let Some(cb) = &notify {
            cb();
        }
    }

    loop {
        let poll_interval = Duration::from_secs(5);
        let wait = poll_interval.saturating_sub(last_poll.elapsed());
        match rx.recv_timeout(wait) {
            Ok(cmd) => match cmd {
                QuickControlCommand::SetBrightness(_) => {}
                QuickControlCommand::ToggleWifi => {
                    toggle_radio(RadioKind::WiFi, "ms-settings:network-wifi");
                    let _ = refresh_radios(&state);
                    if let Some(cb) = &notify {
                        cb();
                    }
                }
                QuickControlCommand::ToggleBluetooth => {
                    toggle_radio(RadioKind::Bluetooth, "ms-settings:bluetooth");
                    let _ = refresh_radios(&state);
                    if let Some(cb) = &notify {
                        cb();
                    }
                }
                QuickControlCommand::OpenMsSettings(uri) => {
                    open_ms_settings(&uri);
                }
                QuickControlCommand::ToggleLiveCaptions => {
                    send_win_ctrl_l();
                    std::thread::sleep(Duration::from_millis(160));
                    if let Ok(mut s) = state.lock() {
                        s.live_captions_active = !s.live_captions_active;
                    }
                    if let Some(cb) = &notify {
                        cb();
                    }
                }
                QuickControlCommand::Refresh => {
                    if refresh_radios(&state) {
                        if let Some(cb) = &notify {
                            cb();
                        }
                    }
                }
            },
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        if last_poll.elapsed() >= Duration::from_secs(5) {
            last_poll = Instant::now();
            if refresh_radios(&state) {
                if let Some(cb) = &notify {
                    cb();
                }
            }
        }
    }
}

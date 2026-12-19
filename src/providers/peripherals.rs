use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAGS_AND_ATTRIBUTES, FILE_FLAG_OVERLAPPED,
    FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

#[link(name = "hid")]
extern "system" {
    fn HidD_SetFeature(hid_device: *mut core::ffi::c_void, report_buf: *const u8, len: u32) -> i32;
    fn HidD_GetFeature(hid_device: *mut core::ffi::c_void, report_buf: *mut u8, len: u32) -> i32;
}

const HID_CLASS_GUID: &str = "4d1e55b2-f16f-11cf-88cb-001111000030";
const AJAZZ_PORT: u16 = 3814;
const AJAZZ_TARGET_ID: i32 = 1754;
const RONGYUAN_VID: u32 = 0x3151;
const AJAZZ_BT_PIDS: &[u32] = &[
    16402, 16403, 16412, 16413, 16415, 16416, 16419, 16420, 16424, 16428, 16439, 20484, 20519,
    20537,
];

#[derive(Debug, Clone)]
pub struct DeviceBatteryState {
    pub kind: &'static str,
    pub name: &'static str,
    pub status: String, // "online" | "sleeping" | "offline" | "driver_unavailable" | "starting"
    pub battery: Option<u8>,
    pub charging: bool,
    pub connection: String,
}

#[derive(Debug, Clone)]
pub struct PeripheralsSnapshot {
    pub enabled: bool,
    pub mouse_enabled: bool,
    pub headset_enabled: bool,
    pub keyboard_enabled: bool,
    pub mouse: DeviceBatteryState,
    pub headset: DeviceBatteryState,
    pub keyboard: DeviceBatteryState,
}

impl PeripheralsSnapshot {
    fn new(enabled: bool, mouse_en: bool, headset_en: bool, kb_en: bool) -> Self {
        let init_status = if enabled { "starting" } else { "offline" }.to_string();
        Self {
            enabled,
            mouse_enabled: mouse_en,
            headset_enabled: headset_en,
            keyboard_enabled: kb_en,
            mouse: DeviceBatteryState {
                kind: "mouse",
                name: "AJAZZ AJ159 Pro",
                status: init_status.clone(),
                battery: None,
                charging: false,
                connection: String::new(),
            },
            headset: DeviceBatteryState {
                kind: "headset",
                name: "Razer BlackShark V2 Pro",
                status: init_status.clone(),
                battery: None,
                charging: false,
                connection: String::new(),
            },
            keyboard: DeviceBatteryState {
                kind: "keyboard",
                name: "Rampage Loyal Pro",
                status: init_status,
                battery: None,
                charging: false,
                connection: String::new(),
            },
        }
    }
}

struct WakeSignal {
    lock: Mutex<u64>,
    cv: Condvar,
}

impl WakeSignal {
    fn new() -> Self {
        Self {
            lock: Mutex::new(0),
            cv: Condvar::new(),
        }
    }

    fn notify(&self) {
        let mut g = self.lock.lock().unwrap();
        *g = g.wrapping_add(1);
        self.cv.notify_all();
    }

    fn wait_timeout(&self, last_seq: &mut u64, dur: Duration) {
        let g = self.lock.lock().unwrap();
        if *g != *last_seq {
            *last_seq = *g;
            return;
        }
        let (g, _) = self.cv.wait_timeout(g, dur).unwrap();
        *last_seq = *g;
    }
}

struct PeripheralsFlags {
    enabled: AtomicBool,
    mouse: AtomicBool,
    headset: AtomicBool,
    keyboard: AtomicBool,
}

#[derive(Clone)]
pub struct PeripheralsHandle {
    snapshot: Arc<Mutex<PeripheralsSnapshot>>,
    flags: Arc<PeripheralsFlags>,
    wake: Arc<WakeSignal>,
}

impl PeripheralsHandle {
    pub fn start(
        initial_enabled: bool,
        mouse_en: bool,
        headset_en: bool,
        keyboard_en: bool,
    ) -> Self {
        let snapshot = Arc::new(Mutex::new(PeripheralsSnapshot::new(
            initial_enabled,
            mouse_en,
            headset_en,
            keyboard_en,
        )));
        let flags = Arc::new(PeripheralsFlags {
            enabled: AtomicBool::new(initial_enabled),
            mouse: AtomicBool::new(mouse_en),
            headset: AtomicBool::new(headset_en),
            keyboard: AtomicBool::new(keyboard_en),
        });
        let wake = Arc::new(WakeSignal::new());

        // Thread 1: Razer Headset & Rampage Keyboard HID polling
        {
            let snap = snapshot.clone();
            let fl = flags.clone();
            let wk = wake.clone();
            std::thread::Builder::new()
                .name("peripherals-hid".to_string())
                .spawn(move || hid_worker_loop(snap, fl, wk))
                .ok();
        }

        // Thread 2: AJAZZ Mouse iot_driver gRPC-web streaming
        {
            let snap = snapshot.clone();
            let fl = flags.clone();
            let wk = wake.clone();
            std::thread::Builder::new()
                .name("peripherals-ajazz".to_string())
                .spawn(move || ajazz_worker_loop(snap, fl, wk))
                .ok();
        }

        Self {
            snapshot,
            flags,
            wake,
        }
    }

    pub fn snapshot(&self) -> PeripheralsSnapshot {
        self.snapshot.lock().unwrap().clone()
    }

    pub fn update_flags(&self, on: bool, mouse: bool, headset: bool, keyboard: bool) {
        let prev_on = self.flags.enabled.swap(on, Ordering::SeqCst);
        let prev_m = self.flags.mouse.swap(mouse, Ordering::SeqCst);
        let prev_h = self.flags.headset.swap(headset, Ordering::SeqCst);
        let prev_k = self.flags.keyboard.swap(keyboard, Ordering::SeqCst);

        {
            let mut s = self.snapshot.lock().unwrap();
            s.enabled = on;
            s.mouse_enabled = mouse;
            s.headset_enabled = headset;
            s.keyboard_enabled = keyboard;
            if on && mouse && (!prev_on || !prev_m) {
                s.mouse.status = "starting".to_string();
            }
            if on && headset && (!prev_on || !prev_h) {
                s.headset.status = "starting".to_string();
            }
            if on && keyboard && (!prev_on || !prev_k) {
                s.keyboard.status = "starting".to_string();
            }
        }
        if prev_on != on || prev_m != mouse || prev_h != headset || prev_k != keyboard {
            self.wake.notify();
        }
    }

    pub fn request_refresh(&self) {
        if self.flags.enabled.load(Ordering::SeqCst) {
            self.wake.notify();
        }
    }
}

// ============================================================================
// Worker 1: Razer BlackShark V2 Pro + Rampage Loyal Pro (Win32 Overlapped HID)
// ============================================================================

fn hid_worker_loop(
    snapshot: Arc<Mutex<PeripheralsSnapshot>>,
    flags: Arc<PeripheralsFlags>,
    wake: Arc<WakeSignal>,
) {
    let mut seq = 0u64;
    let mut last_headset_bat: Option<u8> = None;
    let mut last_kb_bat: Option<u8> = None;

    loop {
        let on = flags.enabled.load(Ordering::SeqCst);
        let h_on = on && flags.headset.load(Ordering::SeqCst);
        let k_on = on && flags.keyboard.load(Ordering::SeqCst);

        if !h_on && !k_on {
            wake.wait_timeout(&mut seq, Duration::from_secs(60));
            continue;
        }

        // 1. Query Razer BlackShark V2 Pro (only when enabled)
        if h_on {
            let rz = query_razer_headset();
            if let Some(b) = rz.battery {
                last_headset_bat = Some(b);
            }
            let mut s = snapshot.lock().unwrap();
            s.headset.battery = rz.battery.or(if rz.dongle_present {
                last_headset_bat
            } else {
                None
            });
            s.headset.charging = rz.is_charging;
            s.headset.connection = if rz.dongle_present {
                "2.4G".to_string()
            } else {
                String::new()
            };
            s.headset.status = if rz.online || rz.is_charging {
                "online".to_string()
            } else if rz.dongle_present {
                "sleeping".to_string()
            } else {
                "offline".to_string()
            };
        }

        if !flags.enabled.load(Ordering::SeqCst) {
            continue;
        }

        // 2. Query Rampage Loyal Pro Keyboard (only when enabled)
        if k_on && flags.keyboard.load(Ordering::SeqCst) {
            let rm = query_rampage_keyboard();
            if let Some(b) = rm.battery {
                last_kb_bat = Some(b);
            }
            let mut s = snapshot.lock().unwrap();
            s.keyboard.battery = rm.battery.or(if rm.dongle_present {
                last_kb_bat
            } else {
                None
            });
            s.keyboard.charging = rm.is_charging;
            s.keyboard.connection = rm.connection;
            s.keyboard.status = if rm.online {
                "online".to_string()
            } else if rm.dongle_present {
                "sleeping".to_string()
            } else {
                "offline".to_string()
            };
        }

        wake.wait_timeout(&mut seq, Duration::from_secs(20));
    }
}

struct RazerReading {
    dongle_present: bool,
    online: bool,
    battery: Option<u8>,
    is_charging: bool,
}

pub fn build_razer_remote_mode() -> [u8; 64] {
    let mut b = [0u8; 64];
    b[0] = 0x02;
    b[1] = 0x80;
    b[2] = 0x07;
    b[5] = 0x50;
    b[6] = 0x41; // "PA"
    b[7] = 0x0E;
    b[8] = 0x00;
    b[9] = 0x02;
    b[10] = 0xE1;
    b[11] = 0x01;
    b
}

pub fn build_razer_get_battery() -> [u8; 64] {
    let mut b = [0u8; 64];
    b[0] = 0x02;
    b[1] = 0x80;
    b[2] = 0x08;
    b[5] = 0x50;
    b[6] = 0x41;
    b[7] = 0x08;
    b[8] = 0x00;
    b[9] = 0x03;
    b[10] = 0x21;
    b
}

pub fn build_razer_get_charging() -> [u8; 64] {
    let mut b = [0u8; 64];
    b[0] = 0x02;
    b[1] = 0x80;
    b[2] = 0x08;
    b[5] = 0x50;
    b[6] = 0x41;
    b[7] = 0x08;
    b[8] = 0x00;
    b[9] = 0x03;
    b[10] = 0x2A;
    b
}

pub fn parse_razer_inbound(buf: &[u8], battery: &mut Option<u8>, is_charging: &mut Option<bool>) {
    if buf.len() < 14 || buf[0] != 0x02 {
        return;
    }
    let valid_len = (buf.len() - 2).min(buf[1] as usize);
    if valid_len < 12 {
        return;
    }
    let end = 2 + valid_len;
    let mut p = 2;
    while p + 12 <= end {
        if buf[p] == 0x50 && buf[p + 1] == 0x49 {
            if p + 13 < end && buf[p + 2] == 0x08 && buf[p + 8] == 0x04 && buf[p + 9] == 0x00 {
                let cmd = buf[p + 10];
                let status = buf[p + 11];
                let data_len = buf[p + 12];
                let val = buf[p + 13];
                if data_len >= 0x01 {
                    if cmd == 0x21 && (status == 0x01 || status == 0x02) && val > 0 && val <= 100 {
                        *battery = Some(val);
                    } else if cmd == 0x2A && status <= 0x02 {
                        *is_charging = Some(val == 0x01);
                    }
                }
            }
        }
        p += 1;
    }
}

fn query_razer_headset() -> RazerReading {
    let subkeys = [
        r"SYSTEM\CurrentControlSet\Enum\HID\VID_1532&PID_0555&MI_03&Col02",
        r"SYSTEM\CurrentControlSet\Enum\HID\VID_1532&PID_0528&MI_03&Col02",
    ];
    let paths = find_hid_paths_from_registry(&subkeys);
    for path in paths {
        let Some(handle) = open_hid_overlapped(&path) else {
            continue;
        };

        let mut battery = None;
        let mut charging = None;
        let mut rbuf = [0u8; 64];

        for _ in 0..3 {
            let _ = hid_write_overlapped(handle, &build_razer_remote_mode(), 100);
            std::thread::sleep(Duration::from_millis(45));

            if battery.is_none() {
                let _ = hid_write_overlapped(handle, &build_razer_get_battery(), 100);
                let deadline = Instant::now() + Duration::from_millis(240);
                while battery.is_none() && Instant::now() < deadline {
                    let rem = deadline
                        .saturating_duration_since(Instant::now())
                        .as_millis() as u32;
                    if let Some(n) = hid_read_overlapped(handle, &mut rbuf, rem.max(20)) {
                        parse_razer_inbound(&rbuf[..n], &mut battery, &mut charging);
                    }
                }
            }

            std::thread::sleep(Duration::from_millis(35));

            if charging.is_none() {
                let _ = hid_write_overlapped(handle, &build_razer_get_charging(), 100);
                let deadline = Instant::now() + Duration::from_millis(260);
                while charging.is_none() && Instant::now() < deadline {
                    let rem = deadline
                        .saturating_duration_since(Instant::now())
                        .as_millis() as u32;
                    if let Some(n) = hid_read_overlapped(handle, &mut rbuf, rem.max(20)) {
                        parse_razer_inbound(&rbuf[..n], &mut battery, &mut charging);
                    }
                }
            }

            if battery.is_some() && charging.is_some() {
                break;
            }
        }

        unsafe {
            let _ = CloseHandle(handle);
        }

        return RazerReading {
            dongle_present: true,
            online: battery.is_some(),
            battery,
            is_charging: charging.unwrap_or(false),
        };
    }

    RazerReading {
        dongle_present: false,
        online: false,
        battery: None,
        is_charging: false,
    }
}

struct RampageReading {
    dongle_present: bool,
    online: bool,
    battery: Option<u8>,
    is_charging: bool,
    connection: String,
}

pub fn build_rampage_cmd3632(cmd: u8) -> [u8; 20] {
    let mut tx = [0u8; 20];
    tx[0] = 0x13;
    tx[1] = cmd;
    tx[2] = 0x01;
    tx[3] = 0x00;
    tx[4] = 0x00;
    let mut sum = 0u8;
    for b in &tx[..19] {
        sum = sum.wrapping_add(*b);
    }
    tx[19] = sum;
    tx
}

pub fn build_rampage_wired_feature() -> [u8; 520] {
    let mut b = [0u8; 520];
    b[0] = 0x09;
    b[2] = 0x87;
    b[5] = 0x02;
    let mut sum_even = 0u8;
    let mut sum_odd = 0u8;
    let mut i = 2;
    while i < 520 {
        sum_even = sum_even.wrapping_add(b[i]);
        sum_odd = sum_odd.wrapping_add(b[i + 1]);
        i += 2;
    }
    b[1] = sum_even.wrapping_add(sum_odd);
    b
}

fn query_rampage_keyboard() -> RampageReading {
    // 1. Check USB Wired Mode (VID_258A & PID_019D)
    let wired_keys = [
        r"SYSTEM\CurrentControlSet\Enum\HID\VID_258A&PID_019D&MI_01&Col01",
        r"SYSTEM\CurrentControlSet\Enum\HID\VID_258A&PID_019D&MI_01&Col02",
        r"SYSTEM\CurrentControlSet\Enum\HID\VID_258A&PID_019D&MI_01",
    ];
    for path in find_hid_paths_from_registry(&wired_keys) {
        if let Some(h) = open_hid_feature_only(&path) {
            let feat = build_rampage_wired_feature();
            let mut pct = None;
            unsafe {
                if HidD_SetFeature(h.0, feat.as_ptr(), feat.len() as u32) != 0 {
                    std::thread::sleep(Duration::from_millis(25));
                    let mut rbuf = [0u8; 520];
                    rbuf[0] = 0x09;
                    if HidD_GetFeature(h.0, rbuf.as_mut_ptr(), rbuf.len() as u32) != 0
                        && rbuf[2] == 0x87
                    {
                        let raw = rbuf[6];
                        if raw > 0 && raw <= 100 {
                            pct = Some(if raw <= 10 { raw * 10 } else { raw });
                        }
                    }
                }
                let _ = CloseHandle(h);
            }
            return RampageReading {
                dongle_present: true,
                online: true,
                battery: pct,
                is_charging: true,
                connection: "USB".to_string(),
            };
        }
    }

    // 2. Check 2.4GHz Wireless Dongle (VID_258A & PID_0150, MI_01&Col01)
    let wireless_keys = [r"SYSTEM\CurrentControlSet\Enum\HID\VID_258A&PID_0150&MI_01&Col01"];
    for path in find_hid_paths_from_registry(&wireless_keys) {
        let Some(handle) = open_hid_overlapped(&path) else {
            continue;
        };

        let mut is_online: Option<bool> = None;
        let mut battery: Option<u8> = None;
        let mut charging: Option<bool> = None;
        let mut rbuf = [0u8; 20];

        let _ = hid_write_overlapped(handle, &build_rampage_cmd3632(0x07), 100);
        let deadline = Instant::now() + Duration::from_millis(220);
        while is_online.is_none() && Instant::now() < deadline {
            let rem = deadline
                .saturating_duration_since(Instant::now())
                .as_millis() as u32;
            if let Some(n) = hid_read_overlapped(handle, &mut rbuf, rem.max(20)) {
                if n >= 7 && rbuf[0] == 0x13 {
                    let cmd = rbuf[1] & 0x7F;
                    if cmd == 0x07 {
                        is_online = Some(rbuf[5] != 0);
                    } else if cmd == 0x0A && rbuf[5] == 0x02 {
                        is_online = Some(rbuf[6] != 0);
                    }
                }
            }
        }

        if is_online == Some(true) {
            let _ = hid_write_overlapped(handle, &build_rampage_cmd3632(0x4A), 100);
            let deadline = Instant::now() + Duration::from_millis(220);
            while battery.is_none() && charging.is_none() && Instant::now() < deadline {
                let rem = deadline
                    .saturating_duration_since(Instant::now())
                    .as_millis() as u32;
                if let Some(n) = hid_read_overlapped(handle, &mut rbuf, rem.max(20)) {
                    if n >= 7 && rbuf[0] == 0x13 && (rbuf[1] & 0x7F) == 0x4A {
                        let p0 = rbuf[5];
                        let p1 = rbuf[6];
                        if p0 > 0 && p0 <= 100 {
                            battery = Some(if p0 <= 10 { p0 * 10 } else { p0 });
                        }
                        charging = Some((p1 & 0xF0) != 0 && (p1 & 0x0F) != 0);
                    }
                }
            }
        }

        unsafe {
            let _ = CloseHandle(handle);
        }

        return RampageReading {
            dongle_present: true,
            online: is_online == Some(true),
            battery,
            is_charging: charging.unwrap_or(false),
            connection: "2.4G".to_string(),
        };
    }

    RampageReading {
        dongle_present: false,
        online: false,
        battery: None,
        is_charging: false,
        connection: String::new(),
    }
}

// ============================================================================
// Win32 HID & Registry Helpers
// ============================================================================

fn find_hid_paths_from_registry(subkeys: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for sub in subkeys {
        let wide = HSTRING::from(*sub);
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(HKEY_LOCAL_MACHINE, &wide, 0, KEY_READ, &mut hkey).is_err() {
                continue;
            }
            let device_part = sub.rsplit('\\').next().unwrap_or("").to_ascii_lowercase();
            let mut idx = 0u32;
            loop {
                let mut name_buf = [0u16; 256];
                let mut name_len = name_buf.len() as u32;
                let res = RegEnumKeyExW(
                    hkey,
                    idx,
                    windows::core::PWSTR(name_buf.as_mut_ptr()),
                    &mut name_len,
                    None,
                    windows::core::PWSTR::null(),
                    None,
                    None,
                );
                if res.is_err() {
                    break;
                }
                idx += 1;
                let inst = String::from_utf16_lossy(&name_buf[..name_len as usize])
                    .to_ascii_lowercase();
                let path = format!(r"\\?\hid#{device_part}#{inst}#{{{HID_CLASS_GUID}}}");
                if !out.iter().any(|p: &String| p.eq_ignore_ascii_case(&path)) {
                    out.push(path);
                }
            }
            let _ = RegCloseKey(hkey);
        }
    }
    out
}

fn open_hid_overlapped(path: &str) -> Option<HANDLE> {
    let wide = HSTRING::from(path);
    unsafe {
        let h = CreateFileW(
            PCWSTR(wide.as_ptr()),
            GENERIC_READ.0 | GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            None,
        )
        .ok()?;
        if h == INVALID_HANDLE_VALUE || h.0.is_null() {
            return None;
        }
        Some(h)
    }
}

fn open_hid_feature_only(path: &str) -> Option<HANDLE> {
    let wide = HSTRING::from(path);
    unsafe {
        let h = CreateFileW(
            PCWSTR(wide.as_ptr()),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .ok()?;
        if h == INVALID_HANDLE_VALUE || h.0.is_null() {
            return None;
        }
        Some(h)
    }
}

fn hid_write_overlapped(handle: HANDLE, data: &[u8], timeout_ms: u32) -> bool {
    unsafe {
        let Ok(ev) = CreateEventW(None, true, false, None) else {
            return false;
        };
        let mut ov = OVERLAPPED {
            hEvent: ev,
            ..Default::default()
        };
        let mut written = 0u32;
        let ok = match WriteFile(handle, Some(data), Some(&mut written), Some(&mut ov)) {
            Ok(()) => true,
            Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                if WaitForSingleObject(ev, timeout_ms) == WAIT_OBJECT_0 {
                    GetOverlappedResult(handle, &ov, &mut written, false).is_ok()
                } else {
                    let _ = CancelIoEx(handle, Some(&ov));
                    let _ = GetOverlappedResult(handle, &ov, &mut written, true);
                    false
                }
            }
            Err(_) => false,
        };
        let _ = CloseHandle(ev);
        ok
    }
}

fn hid_read_overlapped(handle: HANDLE, buf: &mut [u8], timeout_ms: u32) -> Option<usize> {
    unsafe {
        let ev = CreateEventW(None, true, false, None).ok()?;
        let mut ov = OVERLAPPED {
            hEvent: ev,
            ..Default::default()
        };
        let mut read = 0u32;
        let res = match ReadFile(handle, Some(buf), Some(&mut read), Some(&mut ov)) {
            Ok(()) => Some(read as usize),
            Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                if WaitForSingleObject(ev, timeout_ms) == WAIT_OBJECT_0 {
                    GetOverlappedResult(handle, &ov, &mut read, false)
                        .ok()
                        .map(|_| read as usize)
                } else {
                    let _ = CancelIoEx(handle, Some(&ov));
                    let _ = GetOverlappedResult(handle, &ov, &mut read, true);
                    None
                }
            }
            Err(_) => None,
        };
        let _ = CloseHandle(ev);
        res
    }
}

// ============================================================================
// Worker 2: AJAZZ AJ159 Pro (iot_driver gRPC-web on 127.0.0.1:3814)
// ============================================================================

fn ajazz_worker_loop(
    snapshot: Arc<Mutex<PeripheralsSnapshot>>,
    flags: Arc<PeripheralsFlags>,
    wake: Arc<WakeSignal>,
) {
    let mut seq = 0u64;
    let mut last_battery: Option<u8> = None;
    let mut last_feature_poll: Option<Instant> = None;

    loop {
        if !flags.enabled.load(Ordering::SeqCst) || !flags.mouse.load(Ordering::SeqCst) {
            wake.wait_timeout(&mut seq, Duration::from_secs(60));
            continue;
        }

        let addr: SocketAddr = ([127, 0, 0, 1], AJAZZ_PORT).into();
        let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(800)) else {
            {
                let mut s = snapshot.lock().unwrap();
                s.mouse.status = "driver_unavailable".to_string();
                s.mouse.charging = false;
            }
            wake.wait_timeout(&mut seq, Duration::from_secs(8));
            continue;
        };

        let _ = stream.set_read_timeout(Some(Duration::from_secs(12)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));

        // Send HTTP/1.1 gRPC-web POST /driver.DriverGrpc/watchDevList
        let req = concat!(
            "POST /driver.DriverGrpc/watchDevList HTTP/1.1\r\n",
            "Host: 127.0.0.1:3814\r\n",
            "Content-Type: application/grpc-web+proto\r\n",
            "Accept: application/grpc-web+proto\r\n",
            "X-Grpc-Web: 1\r\n",
            "X-User-Agent: grpc-web-javascript/0.1\r\n",
            "Content-Length: 5\r\n",
            "Connection: close\r\n\r\n"
        );
        if stream.write_all(req.as_bytes()).is_err() || stream.write_all(&[0, 0, 0, 0, 0]).is_err()
        {
            wake.wait_timeout(&mut seq, Duration::from_secs(5));
            continue;
        }

        let mut reader = BufReader::new(stream);
        let Ok(chunked) = read_http_headers(&mut reader) else {
            wake.wait_timeout(&mut seq, Duration::from_secs(5));
            continue;
        };

        let mut body_reader = HttpBodyReader::new(reader, chunked);
        let mut header = [0u8; 5];

        while flags.enabled.load(Ordering::SeqCst) && flags.mouse.load(Ordering::SeqCst) {
            if body_reader.read_exact(&mut header).is_err() {
                break;
            }
            let flags = header[0];
            let len = u32::from_be_bytes([header[1], header[2], header[3], header[4]]) as usize;
            if len > 4 * 1024 * 1024 {
                break;
            }
            let mut payload = vec![0u8; len];
            if body_reader.read_exact(&mut payload).is_err() {
                break;
            }
            if (flags & 0x80) != 0 || (flags & 0x01) != 0 {
                break;
            }

            let list = parse_device_list(&payload);
            if let Some(reading) = locate_ajazz_mouse(&list) {
                let mut bat = if reading.battery > 0 && reading.battery <= 100 {
                    Some(reading.battery as u8)
                } else {
                    None
                };
                let mut charging = reading.is_charging;

                // Optional 0x83 feature query for magnetic charging dock
                let feature_due = last_feature_poll
                    .map(|t| t.elapsed() >= Duration::from_secs(15))
                    .unwrap_or(true);
                if reading.online && !charging && feature_due {
                    if let Some(ref dev_path) = reading.device_path {
                        last_feature_poll = Some(Instant::now());
                        let is_dongle = reading.connection == "2.4G";
                        if let Some(feat) = query_ajazz_feature_battery(dev_path, is_dongle) {
                            if let Some(fb) = feat.battery {
                                bat = Some(fb);
                            }
                            if feat.is_charging {
                                charging = true;
                            }
                        }
                    }
                }

                if let Some(b) = bat {
                    last_battery = Some(b);
                }

                let mut s = snapshot.lock().unwrap();
                s.mouse.battery = bat.or(last_battery);
                s.mouse.charging = charging;
                s.mouse.connection = reading.connection;
                s.mouse.status = if reading.online {
                    "online".to_string()
                } else {
                    "sleeping".to_string()
                };
            } else {
                let mut s = snapshot.lock().unwrap();
                s.mouse.status = "offline".to_string();
                s.mouse.charging = false;
            }
        }

        wake.wait_timeout(&mut seq, Duration::from_secs(4));
    }
}

fn read_http_headers<R: BufRead>(reader: &mut R) -> Result<bool, ()> {
    let mut status_line = String::new();
    if reader.read_line(&mut status_line).map_err(|_| ())? == 0 {
        return Err(());
    }
    if !status_line.contains(" 200") {
        return Err(());
    }
    let mut chunked = false;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).map_err(|_| ())? == 0 {
            return Err(());
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if trimmed
            .to_ascii_lowercase()
            .starts_with("transfer-encoding:")
            && trimmed.to_ascii_lowercase().contains("chunked")
        {
            chunked = true;
        }
    }
    Ok(chunked)
}

struct HttpBodyReader<R: BufRead> {
    inner: R,
    chunked: bool,
    chunk_rem: usize,
    eof: bool,
}

impl<R: BufRead> HttpBodyReader<R> {
    fn new(inner: R, chunked: bool) -> Self {
        Self {
            inner,
            chunked,
            chunk_rem: 0,
            eof: false,
        }
    }

    fn read_exact(&mut self, mut buf: &mut [u8]) -> Result<(), ()> {
        if !self.chunked {
            return self.inner.read_exact(buf).map_err(|_| ());
        }
        while !buf.is_empty() {
            if self.eof {
                return Err(());
            }
            if self.chunk_rem == 0 {
                let mut line = String::new();
                if self.inner.read_line(&mut line).map_err(|_| ())? == 0 {
                    return Err(());
                }
                let hex = line.trim().split(';').next().unwrap_or("");
                let sz = usize::from_str_radix(hex, 16).map_err(|_| ())?;
                if sz == 0 {
                    self.eof = true;
                    return Err(());
                }
                self.chunk_rem = sz;
            }
            let to_read = buf.len().min(self.chunk_rem);
            self.inner.read_exact(&mut buf[..to_read]).map_err(|_| ())?;
            buf = &mut buf[to_read..];
            self.chunk_rem -= to_read;
            if self.chunk_rem == 0 {
                let mut crlf = [0u8; 2];
                let _ = self.inner.read_exact(&mut crlf);
            }
        }
        Ok(())
    }
}

fn call_ajazz_unary(path: &str, proto: &[u8]) -> Option<Vec<u8>> {
    let addr: SocketAddr = ([127, 0, 0, 1], AJAZZ_PORT).into();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(600)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(900)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(600)));

    let mut framed = Vec::with_capacity(5 + proto.len());
    framed.push(0u8);
    framed.extend_from_slice(&(proto.len() as u32).to_be_bytes());
    framed.extend_from_slice(proto);

    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{AJAZZ_PORT}\r\nContent-Type: application/grpc-web+proto\r\nAccept: application/grpc-web+proto\r\nX-Grpc-Web: 1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        framed.len()
    );
    stream.write_all(req.as_bytes()).ok()?;
    stream.write_all(&framed).ok()?;

    let mut reader = BufReader::new(stream);
    let chunked = read_http_headers(&mut reader).ok()?;
    let mut body = HttpBodyReader::new(reader, chunked);
    let mut hdr = [0u8; 5];
    body.read_exact(&mut hdr).ok()?;
    if (hdr[0] & 0x80) != 0 {
        return None;
    }
    let len = u32::from_be_bytes([hdr[1], hdr[2], hdr[3], hdr[4]]) as usize;
    if len > 1024 * 1024 {
        return None;
    }
    let mut payload = vec![0u8; len];
    body.read_exact(&mut payload).ok()?;
    Some(payload)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeatureBatteryReading {
    pub battery: Option<u8>,
    pub is_charging: bool,
    pub is_full: bool,
}

fn query_ajazz_feature_battery(dev_path: &str, is_dongle: bool) -> Option<FeatureBatteryReading> {
    let mut cmd = [0u8; 8];
    cmd[0] = 0x83;
    let mut w = ProtoWriter::new();
    w.string(1, dev_path);
    w.bytes(2, &cmd);
    if is_dongle {
        w.varint(4, 2);
    }
    call_ajazz_unary("/driver.DriverGrpc/sendRawFeature", &w.buf)?;
    std::thread::sleep(Duration::from_millis(35));

    let mut rw = ProtoWriter::new();
    rw.string(1, dev_path);
    let resp = call_ajazz_unary("/driver.DriverGrpc/readRawFeature", &rw.buf)?;
    parse_res_read_battery(&resp)
}

pub fn parse_res_read_battery(data: &[u8]) -> Option<FeatureBatteryReading> {
    let mut err = String::new();
    let mut msg: Option<&[u8]> = None;
    let mut r = ProtoReader::new(data);
    while let Some((f, wt)) = r.read_tag() {
        if f == 1 && wt == 2 {
            err = r.read_string();
        } else if f == 2 && wt == 2 {
            msg = Some(r.read_bytes());
        } else {
            r.skip(wt);
        }
    }
    if !err.is_empty() {
        return None;
    }
    let msg = msg?;
    if msg.len() < 3 {
        return None;
    }
    let off = if msg[0] == 0x83 {
        0
    } else if msg.len() >= 4 && msg[1] == 0x83 {
        1
    } else {
        return None;
    };
    let bat = msg[off + 1];
    let state = msg[off + 2];
    if bat > 100 || state > 2 {
        return None;
    }
    Some(FeatureBatteryReading {
        battery: if bat > 0 { Some(bat) } else { None },
        is_charging: state == 1,
        is_full: state == 2,
    })
}

// ============================================================================
// Minimal Protobuf Reader / Writer + AJAZZ DeviceList Parser
// ============================================================================

struct ProtoReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> ProtoReader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn read_varint(&mut self) -> u64 {
        let mut out = 0u64;
        let mut shift = 0u32;
        while self.pos < self.buf.len() && shift < 64 {
            let b = self.buf[self.pos];
            self.pos += 1;
            out |= ((b & 0x7F) as u64) << shift;
            if (b & 0x80) == 0 {
                break;
            }
            shift += 7;
        }
        out
    }

    fn read_tag(&mut self) -> Option<(u32, u32)> {
        if self.pos >= self.buf.len() {
            return None;
        }
        let tag = self.read_varint();
        if tag == 0 {
            return None;
        }
        Some(((tag >> 3) as u32, (tag & 0x07) as u32))
    }

    fn read_bytes(&mut self) -> &'a [u8] {
        let len = self.read_varint() as usize;
        let end = self.pos.saturating_add(len).min(self.buf.len());
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        slice
    }

    fn read_string(&mut self) -> String {
        String::from_utf8_lossy(self.read_bytes()).into_owned()
    }

    fn skip(&mut self, wt: u32) {
        match wt {
            0 => {
                let _ = self.read_varint();
            }
            1 => {
                self.pos = self.pos.saturating_add(8).min(self.buf.len());
            }
            2 => {
                let _ = self.read_bytes();
            }
            5 => {
                self.pos = self.pos.saturating_add(4).min(self.buf.len());
            }
            _ => {
                self.pos = self.buf.len();
            }
        }
    }
}

pub struct ProtoWriter {
    pub buf: Vec<u8>,
}

impl ProtoWriter {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub fn write_varint(&mut self, mut v: u64) {
        loop {
            let mut b = (v & 0x7F) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            self.buf.push(b);
            if v == 0 {
                break;
            }
        }
    }

    pub fn varint(&mut self, field: u32, v: u64) -> &mut Self {
        self.write_varint(((field as u64) << 3) | 0);
        self.write_varint(v);
        self
    }

    pub fn bytes(&mut self, field: u32, data: &[u8]) -> &mut Self {
        self.write_varint(((field as u64) << 3) | 2);
        self.write_varint(data.len() as u64);
        self.buf.extend_from_slice(data);
        self
    }

    pub fn string(&mut self, field: u32, s: &str) -> &mut Self {
        self.bytes(field, s.as_bytes())
    }
}

#[derive(Debug, Default)]
pub struct Status24 {
    pub battery: u32,
    pub is_online: bool,
}

#[derive(Debug, Default)]
pub struct AjazzDevice {
    pub is24: bool,
    pub path: String,
    pub id: i64,
    pub battery: u32,
    pub is_online: bool,
    pub vid: u32,
    pub pid: u32,
}

#[derive(Debug, Default)]
pub struct DangleCommon {
    pub mouse: Option<Status24>,
    pub path: String,
    pub mouse_id: u32,
    pub vid: u32,
}

#[derive(Debug, Default)]
pub struct DjDev {
    pub dev: Option<AjazzDevice>,
    pub dangle: Option<DangleCommon>,
}

#[derive(Debug, Default)]
pub struct DeviceList {
    pub devices: Vec<DjDev>,
}

#[derive(Debug, Clone)]
pub struct MouseReading {
    pub connection: String,
    pub battery: u32,
    pub online: bool,
    pub is_charging: bool,
    pub device_path: Option<String>,
}

pub fn parse_device_list(data: &[u8]) -> DeviceList {
    let mut list = DeviceList::default();
    let mut r = ProtoReader::new(data);
    while let Some((f, wt)) = r.read_tag() {
        if f == 1 && wt == 2 {
            list.devices.push(parse_dj_dev(r.read_bytes()));
        } else {
            r.skip(wt);
        }
    }
    list
}

fn parse_dj_dev(data: &[u8]) -> DjDev {
    let mut out = DjDev::default();
    let mut r = ProtoReader::new(data);
    while let Some((f, wt)) = r.read_tag() {
        if f == 1 && wt == 2 {
            out.dev = Some(parse_device(r.read_bytes()));
        } else if f == 2 && wt == 2 {
            out.dangle = Some(parse_dangle_common(r.read_bytes()));
        } else {
            r.skip(wt);
        }
    }
    out
}

fn parse_device(data: &[u8]) -> AjazzDevice {
    let mut d = AjazzDevice::default();
    let mut r = ProtoReader::new(data);
    while let Some((f, wt)) = r.read_tag() {
        match (f, wt) {
            (2, 0) => d.is24 = r.read_varint() != 0,
            (3, 2) => d.path = r.read_string(),
            (4, 0) => d.id = r.read_varint() as i64,
            (5, 0) => d.battery = r.read_varint() as u32,
            (6, 0) => d.is_online = r.read_varint() != 0,
            (7, 0) => d.vid = r.read_varint() as u32,
            (8, 0) => d.pid = r.read_varint() as u32,
            _ => r.skip(wt),
        }
    }
    d
}

fn parse_dangle_common(data: &[u8]) -> DangleCommon {
    let mut g = DangleCommon::default();
    let mut r = ProtoReader::new(data);
    while let Some((f, wt)) = r.read_tag() {
        match (f, wt) {
            (2, 2) => g.mouse = parse_dangle_status(r.read_bytes()),
            (3, 2) => g.path = r.read_string(),
            (6, 0) => g.mouse_id = r.read_varint() as u32,
            (7, 0) => g.vid = r.read_varint() as u32,
            _ => r.skip(wt),
        }
    }
    g
}

fn parse_dangle_status(data: &[u8]) -> Option<Status24> {
    let mut status = None;
    let mut r = ProtoReader::new(data);
    while let Some((f, wt)) = r.read_tag() {
        if f == 2 && wt == 2 {
            status = Some(parse_status24(r.read_bytes()));
        } else if f == 1 && wt == 2 {
            let _ = r.read_bytes();
            status = None;
        } else {
            r.skip(wt);
        }
    }
    status
}

fn parse_status24(data: &[u8]) -> Status24 {
    let mut s = Status24::default();
    let mut r = ProtoReader::new(data);
    while let Some((f, wt)) = r.read_tag() {
        match (f, wt) {
            (1, 0) => s.battery = r.read_varint() as u32,
            (2, 0) => s.is_online = r.read_varint() != 0,
            _ => r.skip(wt),
        }
    }
    s
}

fn is_target_mouse_id(id: i64) -> bool {
    if id == 0 {
        return false;
    }
    let base_low = (id & 0x7FFF_FFFF) as i32;
    let base_abs = (id.wrapping_abs() & 0x7FFF_FFFF) as i32;
    base_low == AJAZZ_TARGET_ID || base_abs == AJAZZ_TARGET_ID
}

pub fn locate_ajazz_mouse(list: &DeviceList) -> Option<MouseReading> {
    let mut candidates = Vec::new();
    for entry in &list.devices {
        if let Some(d) = &entry.dev {
            if is_target_mouse_id(d.id) {
                let is_bt =
                    d.id > 0 && d.vid == RONGYUAN_VID && AJAZZ_BT_PIDS.contains(&d.pid);
                let conn = if is_bt {
                    "Bluetooth"
                } else if d.is24 {
                    "2.4G"
                } else {
                    "USB"
                };
                candidates.push(MouseReading {
                    connection: conn.to_string(),
                    battery: d.battery,
                    online: d.is_online || conn == "USB",
                    is_charging: conn == "USB",
                    device_path: if d.path.trim().is_empty() {
                        None
                    } else {
                        Some(d.path.clone())
                    },
                });
            }
        }
        if let Some(g) = &entry.dangle {
            if g.mouse_id != 0 && is_target_mouse_id(g.mouse_id as i64) {
                candidates.push(MouseReading {
                    connection: "2.4G".to_string(),
                    battery: g.mouse.as_ref().map(|m| m.battery).unwrap_or(0),
                    online: g.mouse.as_ref().map(|m| m.is_online).unwrap_or(false),
                    is_charging: false,
                    device_path: if g.path.trim().is_empty() {
                        None
                    } else {
                        Some(g.path.clone())
                    },
                });
            }
        }
    }

    if candidates.is_empty() {
        for entry in &list.devices {
            if let Some(g) = &entry.dangle {
                if g.mouse_id != 0 && g.vid == RONGYUAN_VID {
                    candidates.push(MouseReading {
                        connection: "2.4G".to_string(),
                        battery: g.mouse.as_ref().map(|m| m.battery).unwrap_or(0),
                        online: g.mouse.as_ref().map(|m| m.is_online).unwrap_or(false),
                        is_charging: false,
                        device_path: if g.path.trim().is_empty() {
                            None
                        } else {
                            Some(g.path.clone())
                        },
                    });
                }
            }
        }
    }

    if candidates.is_empty() {
        return None;
    }

    // Merge wired charging + dongle battery % if both present
    if let Some(wired) = candidates
        .iter()
        .find(|c| c.connection == "USB" && c.online)
        .cloned()
    {
        let best_bat = if wired.battery > 0 {
            wired.battery
        } else {
            candidates
                .iter()
                .find(|c| c.battery > 0 && c.battery <= 100)
                .map(|c| c.battery)
                .unwrap_or(0)
        };
        return Some(MouseReading {
            battery: best_bat,
            online: true,
            is_charging: true,
            ..wired
        });
    }

    candidates.sort_by_key(|c| {
        (
            !(c.online && c.connection != "USB" && c.battery > 0),
            !(c.connection != "USB"),
            !c.online,
        )
    });
    candidates.into_iter().next()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryAlert {
    pub device_name: String,
    pub threshold: u8,
    pub battery: u8,
}

#[derive(Debug, Default)]
struct DeviceAlertState {
    initialized: bool,
    last_notified_tier: Option<u8>,
}

/// Tracks battery thresholds (50%, 20%, 10%) per peripheral with hysteresis so
/// alerts fire cleanly once per threshold crossing and reset after recharging.
#[derive(Debug, Default)]
pub struct BatteryAlertTracker {
    mouse: DeviceAlertState,
    headset: DeviceAlertState,
    keyboard: DeviceAlertState,
}

impl BatteryAlertTracker {
    pub fn check(&mut self, snap: &PeripheralsSnapshot) -> Vec<BatteryAlert> {
        let mut alerts = Vec::new();
        if !snap.enabled {
            return alerts;
        }
        if snap.mouse_enabled {
            if let Some(a) = Self::eval_device(&mut self.mouse, &snap.mouse) {
                alerts.push(a);
            }
        }
        if snap.headset_enabled {
            if let Some(a) = Self::eval_device(&mut self.headset, &snap.headset) {
                alerts.push(a);
            }
        }
        if snap.keyboard_enabled {
            if let Some(a) = Self::eval_device(&mut self.keyboard, &snap.keyboard) {
                alerts.push(a);
            }
        }
        alerts
    }

    fn tier_for(pct: u8) -> Option<u8> {
        if pct <= 10 {
            Some(10)
        } else if pct <= 20 {
            Some(20)
        } else if pct <= 50 {
            Some(50)
        } else {
            None
        }
    }

    fn eval_device(st: &mut DeviceAlertState, dev: &DeviceBatteryState) -> Option<BatteryAlert> {
        if dev.status != "online" {
            return None;
        }
        let pct = dev.battery?;

        // Recharging or recovered above threshold (+5% hysteresis): relax alert floor
        if dev.charging {
            st.initialized = true;
            if pct >= 55 {
                st.last_notified_tier = None;
            } else if pct >= 25 && matches!(st.last_notified_tier, Some(10 | 20)) {
                st.last_notified_tier = Some(50);
            } else if pct >= 15 && st.last_notified_tier == Some(10) {
                st.last_notified_tier = Some(20);
            }
            return None;
        }

        if pct >= 55 {
            st.initialized = true;
            st.last_notified_tier = None;
            return None;
        } else if pct >= 25 && matches!(st.last_notified_tier, Some(10 | 20)) {
            st.last_notified_tier = Some(50);
        } else if pct >= 15 && st.last_notified_tier == Some(10) {
            st.last_notified_tier = Some(20);
        }

        let tier = Self::tier_for(pct)?;

        if !st.initialized {
            st.initialized = true;
            st.last_notified_tier = Some(tier);
            // On startup, alert immediately if already low/critical (<=20%) or right at 50%
            if tier <= 20 || pct == 50 {
                return Some(BatteryAlert {
                    device_name: dev.name.to_string(),
                    threshold: tier,
                    battery: pct,
                });
            }
            return None;
        }

        let should_fire = match st.last_notified_tier {
            None => true,
            Some(prev) => tier < prev,
        };
        if should_fire {
            st.last_notified_tier = Some(tier);
            return Some(BatteryAlert {
                device_name: dev.name.to_string(),
                threshold: tier,
                battery: pct,
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn razer_packet_builders_and_parser() {
        let bat_req = build_razer_get_battery();
        let chg_req = build_razer_get_charging();
        assert_eq!(bat_req[0], 0x02);
        assert_eq!(bat_req[5], 0x50);
        assert_eq!(bat_req[6], 0x41);
        assert_eq!(bat_req[10], 0x21);
        assert_eq!(chg_req[10], 0x2A);

        let mut bat_resp = [0u8; 64];
        let raw_bat: &[u8] = &[
            0x02, 0x1C, 0x50, 0x49, 0x08, 0x00, 0xEF, 0x92, 0xDA, 0xE8, 0x04, 0x00, 0x21, 0x01,
            0x01, 0x30,
        ];
        bat_resp[..raw_bat.len()].copy_from_slice(raw_bat);
        let mut b = None;
        let mut c = None;
        parse_razer_inbound(&bat_resp, &mut b, &mut c);
        assert_eq!(b, Some(48));
        assert_eq!(c, None);

        let mut chg_resp = [0u8; 64];
        let raw_chg: &[u8] = &[
            0x02, 0x0E, 0x50, 0x49, 0x08, 0x00, 0x3C, 0xED, 0x04, 0xD3, 0x04, 0x00, 0x2A, 0x00,
            0x01, 0x01,
        ];
        chg_resp[..raw_chg.len()].copy_from_slice(raw_chg);
        parse_razer_inbound(&chg_resp, &mut b, &mut c);
        assert_eq!(c, Some(true));
    }

    #[test]
    fn rampage_packet_checksums() {
        let online = build_rampage_cmd3632(0x07);
        let power = build_rampage_cmd3632(0x4A);
        let wired = build_rampage_wired_feature();
        assert_eq!(online[0], 0x13);
        assert_eq!(online[19], 0x1B);
        assert_eq!(power[19], 0x5E);
        assert_eq!(wired[0], 0x09);
        assert_eq!(wired[2], 0x87);
    }

    #[test]
    fn ajazz_proto_parse_and_0x83_feature() {
        let mut s24 = ProtoWriter::new();
        s24.varint(1, 87).varint(2, 1);
        let mut ds = ProtoWriter::new();
        ds.bytes(2, &s24.buf);
        let mut dangle = ProtoWriter::new();
        dangle
            .bytes(2, &ds.buf)
            .string(3, r"\\?\hid#vid_3151&pid_5008")
            .varint(6, 0x8000_0000 | 1754)
            .varint(7, 0x3151);
        let mut dj = ProtoWriter::new();
        dj.bytes(2, &dangle.buf);
        let mut dl = ProtoWriter::new();
        dl.bytes(1, &dj.buf);

        let parsed = parse_device_list(&dl.buf);
        let r = locate_ajazz_mouse(&parsed).unwrap();
        assert_eq!(r.connection, "2.4G");
        assert_eq!(r.battery, 87);
        assert!(r.online);

        let mut feat = ProtoWriter::new();
        feat.bytes(2, &[0x83, 74, 0x01, 0, 0, 0, 0, 0]);
        let fr = parse_res_read_battery(&feat.buf).unwrap();
        assert_eq!(fr.battery, Some(74));
        assert!(fr.is_charging);
    }

    #[test]
    fn battery_alerts_fire_at_50_20_10_and_reset_on_charge() {
        let mut tracker = BatteryAlertTracker::default();
        let mut snap = PeripheralsSnapshot::new(true, true, false, false);
        snap.mouse.status = "online".into();

        // Start above 50%: no alert
        snap.mouse.battery = Some(60);
        assert!(tracker.check(&snap).is_empty());

        // Drop to 50%: fires 50% alert once
        snap.mouse.battery = Some(50);
        let a = tracker.check(&snap);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].threshold, 50);

        // Stays at 49% or bounces 51% (within hysteresis): no duplicate
        snap.mouse.battery = Some(49);
        assert!(tracker.check(&snap).is_empty());
        snap.mouse.battery = Some(51);
        assert!(tracker.check(&snap).is_empty());
        snap.mouse.battery = Some(48);
        assert!(tracker.check(&snap).is_empty());

        // Drop to 20%: fires 20% alert
        snap.mouse.battery = Some(20);
        let a = tracker.check(&snap);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].threshold, 20);

        // Drop to 10%: fires 10% alert
        snap.mouse.battery = Some(10);
        let a = tracker.check(&snap);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].threshold, 10);

        // Recharged to 80%, then drops to 50% again: alerts again
        snap.mouse.charging = true;
        snap.mouse.battery = Some(80);
        assert!(tracker.check(&snap).is_empty());
        snap.mouse.charging = false;
        snap.mouse.battery = Some(50);
        let a = tracker.check(&snap);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].threshold, 50);
    }
}

use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

#[repr(C)]
struct IpOptionInformation {
    ttl: u8,
    tos: u8,
    flags: u8,
    options_size: u8,
    options_data: *mut u8,
}

#[repr(C)]
struct IcmpEchoReply {
    address: u32,
    status: u32,
    round_trip_time: u32,
    data_size: u16,
    reserved: u16,
    data: *mut core::ffi::c_void,
    options: IpOptionInformation,
}

#[link(name = "iphlpapi")]
extern "system" {
    fn IcmpCreateFile() -> isize;
    fn IcmpCloseHandle(icmp_handle: isize) -> i32;
    fn IcmpSendEcho(
        icmp_handle: isize,
        destination_address: u32,
        request_data: *const core::ffi::c_void,
        request_size: u16,
        request_options: *const IpOptionInformation,
        reply_buffer: *mut core::ffi::c_void,
        reply_size: u32,
        timeout: u32,
    ) -> u32;
}

pub const PING_TARGETS: [(&str, &str, &str); 3] = [
    ("cf", "1.1.1.1", "1.1.1.1"),
    ("google", "8.8.8.8", "8.8.8.8"),
    ("valve", "Valve EU", "155.133.248.34"),
];

#[derive(Debug, Clone)]
pub struct PingSnapshot {
    pub target_id: String,
    pub target_label: String,
    pub running: bool,
    pub current_ms: Option<u32>,
    pub avg_ms: u32,
    pub jitter_ms: u32,
    pub loss_pct: f32,
    pub history: Vec<f32>,
}

impl Default for PingSnapshot {
    fn default() -> Self {
        Self {
            target_id: "cf".to_string(),
            target_label: "1.1.1.1".to_string(),
            running: true,
            current_ms: None,
            avg_ms: 0,
            jitter_ms: 0,
            loss_pct: 0.0,
            history: Vec::new(),
        }
    }
}

#[derive(Clone)]
pub struct PingHandle {
    state: Arc<Mutex<PingSnapshot>>,
    wake: Arc<(Mutex<bool>, Condvar)>,
    visible: Arc<AtomicBool>,
}

impl PingHandle {
    pub fn start(notify_redraw: Option<Arc<dyn Fn() + Send + Sync>>) -> Self {
        let state = Arc::new(Mutex::new(PingSnapshot::default()));
        let wake = Arc::new((Mutex::new(false), Condvar::new()));
        let visible = Arc::new(AtomicBool::new(false));

        let state_bg = state.clone();
        let wake_bg = wake.clone();
        let visible_bg = visible.clone();

        std::thread::Builder::new()
            .name("ping-worker".into())
            .spawn(move || {
                let mut sent = 0u32;
                let mut lost = 0u32;
                let mut last_target = String::from("cf");

                loop {
                    let is_visible = visible_bg.load(Ordering::Relaxed);
                    let (running, target_id) = {
                        let s = state_bg.lock().unwrap_or_else(|e| e.into_inner());
                        (s.running, s.target_id.clone())
                    };

                    if target_id != last_target {
                        last_target = target_id.clone();
                        sent = 0;
                        lost = 0;
                    }

                    if is_visible && running {
                        let ip_str = PING_TARGETS
                            .iter()
                            .find(|(id, _, _)| *id == target_id)
                            .map(|(_, _, ip)| *ip)
                            .unwrap_or("1.1.1.1");

                        let sample = icmp_ping_once(ip_str, 1200);
                        sent += 1;
                        if sample.is_none() {
                            lost += 1;
                        }

                        {
                            let mut s = state_bg.lock().unwrap_or_else(|e| e.into_inner());
                            if s.target_id == target_id {
                                s.current_ms = sample;
                                if let Some(ms) = sample {
                                    s.history.push(ms as f32);
                                    if s.history.len() > 30 {
                                        s.history.remove(0);
                                    }
                                    let sum: f32 = s.history.iter().sum();
                                    s.avg_ms = (sum / s.history.len() as f32).round() as u32;
                                    if s.history.len() >= 2 {
                                        let mut jsum = 0.0f32;
                                        for w in s.history.windows(2) {
                                            jsum += (w[1] - w[0]).abs();
                                        }
                                        s.jitter_ms =
                                            (jsum / (s.history.len() - 1) as f32).round() as u32;
                                    }
                                }
                                s.loss_pct = if sent > 0 {
                                    (lost as f32 / sent as f32) * 100.0
                                } else {
                                    0.0
                                };
                            }
                        }

                        if visible_bg.load(Ordering::Relaxed) {
                            if let Some(ref cb) = notify_redraw {
                                cb();
                            }
                        }
                    }

                    let wait_dur = if is_visible && running {
                        Duration::from_secs(2)
                    } else {
                        Duration::from_secs(30)
                    };
                    let (lock, cvar) = &*wake_bg;
                    let mut triggered = lock.lock().unwrap_or_else(|e| e.into_inner());
                    if !*triggered {
                        let (guard, _) = cvar
                            .wait_timeout(triggered, wait_dur)
                            .unwrap_or_else(|e| e.into_inner());
                        triggered = guard;
                    }
                    *triggered = false;
                }
            })
            .ok();

        Self {
            state,
            wake,
            visible,
        }
    }

    pub fn set_visible(&self, vis: bool) {
        let prev = self.visible.swap(vis, Ordering::Relaxed);
        if vis && !prev {
            let (lock, cvar) = &*self.wake;
            *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
            cvar.notify_one();
        }
    }

    #[cfg(test)]
    pub fn mock() -> Self {
        Self {
            state: Arc::new(Mutex::new(PingSnapshot {
                target_id: "cf".into(),
                target_label: "1.1.1.1".into(),
                running: true,
                current_ms: Some(24),
                avg_ms: 25,
                jitter_ms: 2,
                loss_pct: 0.0,
                history: vec![24.0, 26.0, 23.0, 25.0, 24.0],
            })),
            wake: Arc::new((Mutex::new(false), Condvar::new())),
            visible: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn snapshot(&self) -> PingSnapshot {
        self.state.lock().unwrap().clone()
    }

    pub fn set_target(&self, id: &str) {
        if let Some((tid, label, _)) = PING_TARGETS.iter().find(|(t, _, _)| *t == id) {
            let mut s = self.state.lock().unwrap();
            s.target_id = (*tid).to_string();
            s.target_label = (*label).to_string();
            s.current_ms = None;
            s.avg_ms = 0;
            s.jitter_ms = 0;
            s.loss_pct = 0.0;
            s.history.clear();
            drop(s);
            self.notify_wake();
        }
    }

    pub fn toggle_running(&self) {
        {
            let mut s = self.state.lock().unwrap();
            s.running = !s.running;
        }
        self.notify_wake();
    }

    fn notify_wake(&self) {
        let (lock, cvar) = &*self.wake;
        let mut t = lock.lock().unwrap();
        *t = true;
        cvar.notify_one();
    }
}

fn icmp_ping_once(ip_str: &str, timeout_ms: u32) -> Option<u32> {
    let ip: Ipv4Addr = ip_str.parse().ok()?;
    let addr_u32 = u32::from_ne_bytes(ip.octets());
    unsafe {
        let handle = IcmpCreateFile();
        if handle == 0 || handle == -1 {
            return None;
        }
        let payload = [0x44u8; 32];
        let mut reply_buf = [0u8; std::mem::size_of::<IcmpEchoReply>() + 64];
        let count = IcmpSendEcho(
            handle,
            addr_u32,
            payload.as_ptr() as *const _,
            payload.len() as u16,
            std::ptr::null(),
            reply_buf.as_mut_ptr() as *mut _,
            reply_buf.len() as u32,
            timeout_ms,
        );
        IcmpCloseHandle(handle);
        if count > 0 {
            let reply = std::ptr::read_unaligned(reply_buf.as_ptr() as *const IcmpEchoReply);
            if reply.status == 0 {
                return Some(reply.round_trip_time);
            }
        }
        None
    }
}

use std::collections::VecDeque;
use std::time::Instant;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

const HISTORY_LEN: usize = 32;

#[derive(Debug, Clone)]
pub struct SystemSnapshot {
    pub cpu_percent: f32,
    pub ram_percent: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub download_bps: f64,
    pub upload_bps: f64,
    pub cpu_history: VecDeque<f32>,
    pub down_history: VecDeque<f32>,
    pub up_history: VecDeque<f32>,
}

impl Default for SystemSnapshot {
    fn default() -> Self {
        Self {
            cpu_percent: 0.0,
            ram_percent: 0.0,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            download_bps: 0.0,
            upload_bps: 0.0,
            cpu_history: VecDeque::from(vec![0.0; HISTORY_LEN]),
            down_history: VecDeque::from(vec![0.0; HISTORY_LEN]),
            up_history: VecDeque::from(vec![0.0; HISTORY_LEN]),
        }
    }
}

pub struct SystemMonitor {
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    prev_in_octets: u64,
    prev_out_octets: u64,
    prev_time: Instant,
    initialized: bool,
    pub snapshot: SystemSnapshot,
}

impl SystemMonitor {
    pub fn new() -> Self {
        let mut m = Self {
            prev_idle: 0,
            prev_kernel: 0,
            prev_user: 0,
            prev_in_octets: 0,
            prev_out_octets: 0,
            prev_time: Instant::now(),
            initialized: false,
            snapshot: SystemSnapshot::default(),
        };
        m.sample();
        m
    }

    pub fn sample(&mut self) -> &SystemSnapshot {
        let now = Instant::now();
        let dt = now.duration_since(self.prev_time).as_secs_f64().max(0.05);

        // 1. CPU via GetSystemTimes
        let (idle, kernel, user) = read_cpu_times();
        if self.initialized {
            let d_idle = idle.saturating_sub(self.prev_idle);
            let d_kernel = kernel.saturating_sub(self.prev_kernel);
            let d_user = user.saturating_sub(self.prev_user);
            let total = d_kernel.saturating_add(d_user);
            if total > 0 {
                let busy = total.saturating_sub(d_idle);
                self.snapshot.cpu_percent = ((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32;
            }
        }
        self.prev_idle = idle;
        self.prev_kernel = kernel;
        self.prev_user = user;

        // 2. RAM via GlobalMemoryStatusEx
        let (used_gb, total_gb, ram_pct) = read_memory();
        self.snapshot.ram_used_gb = used_gb;
        self.snapshot.ram_total_gb = total_gb;
        self.snapshot.ram_percent = ram_pct;

        // 3. Network via GetIfTable2
        let (in_octets, out_octets) = read_network_octets();
        if self.initialized {
            let d_in = in_octets.saturating_sub(self.prev_in_octets) as f64;
            let d_out = out_octets.saturating_sub(self.prev_out_octets) as f64;
            self.snapshot.download_bps = d_in / dt;
            self.snapshot.upload_bps = d_out / dt;
        }
        self.prev_in_octets = in_octets;
        self.prev_out_octets = out_octets;
        self.prev_time = now;
        self.initialized = true;

        push_history(&mut self.snapshot.cpu_history, self.snapshot.cpu_percent);
        push_history(
            &mut self.snapshot.down_history,
            (self.snapshot.download_bps / 1024.0) as f32,
        );
        push_history(
            &mut self.snapshot.up_history,
            (self.snapshot.upload_bps / 1024.0) as f32,
        );

        &self.snapshot
    }
}

fn push_history(buf: &mut VecDeque<f32>, val: f32) {
    if buf.len() >= HISTORY_LEN {
        buf.pop_front();
    }
    buf.push_back(val);
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn read_cpu_times() -> (u64, u64, u64) {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe {
        if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
            return (
                filetime_to_u64(idle),
                filetime_to_u64(kernel),
                filetime_to_u64(user),
            );
        }
    }
    (0, 0, 0)
}

fn read_memory() -> (f32, f32, f32) {
    let mut mem = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe {
        if GlobalMemoryStatusEx(&mut mem).is_ok() {
            let total_gb = mem.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0);
            let avail_gb = mem.ullAvailPhys as f64 / (1024.0 * 1024.0 * 1024.0);
            let used_gb = (total_gb - avail_gb).max(0.0);
            let pct = mem.dwMemoryLoad as f32;
            return (used_gb as f32, total_gb as f32, pct);
        }
    }
    (0.0, 0.0, 0.0)
}

fn read_network_octets() -> (u64, u64) {
    let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    unsafe {
        if GetIfTable2(&mut table_ptr).is_err() || table_ptr.is_null() {
            return (0, 0);
        }
        let num = (*table_ptr).NumEntries as usize;
        let rows_ptr = (*table_ptr).Table.as_ptr();
        let rows = std::slice::from_raw_parts(rows_ptr, num);

        let mut total_in: u64 = 0;
        let mut total_out: u64 = 0;

        for row in rows {
            // Skip loopback (type 24), software/tunnel interfaces, and down adapters
            if row.OperStatus != IfOperStatusUp {
                continue;
            }
            if row.Type == 24 || row.Type == 131 {
                continue;
            }
            // Only count physical/hardware-backed or primary adapters (avoid double-counting filter drivers)
            if row.InterfaceAndOperStatusFlags._bitfield & 0x01 == 0 {
                continue;
            }
            total_in = total_in.saturating_add(row.InOctets);
            total_out = total_out.saturating_add(row.OutOctets);
        }

        FreeMibTable(table_ptr as *const _);
        (total_in, total_out)
    }
}

pub fn format_speed(bps: f64) -> String {
    if bps < 1024.0 {
        format!("{:.0} B/s", bps.max(0.0))
    } else if bps < 1024.0 * 1024.0 {
        format!("{:.1} KB/s", bps / 1024.0)
    } else if bps < 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} MB/s", bps / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB/s", bps / (1024.0 * 1024.0 * 1024.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_formatting() {
        assert_eq!(format_speed(512.0), "512 B/s");
        assert_eq!(format_speed(2048.0), "2.0 KB/s");
        assert_eq!(format_speed(12.5 * 1024.0 * 1024.0), "12.50 MB/s");
    }
}

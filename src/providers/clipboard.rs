use chrono::Local;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};

const CF_UNICODETEXT: u32 = 13;
const MAX_CLIPBOARD_ITEMS: usize = 15;

#[derive(Debug, Clone)]
pub struct ClipboardEntry {
    pub id: u64,
    pub text: String,
    pub preview: String,
    pub time_label: String,
    pub pinned: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ClipboardSnapshot {
    pub items: Vec<ClipboardEntry>,
    pub copied_id: Option<u64>,
}

#[derive(Clone)]
pub struct ClipboardHandle {
    state: Arc<Mutex<ClipboardSnapshot>>,
    last_seq: Arc<Mutex<u32>>,
    next_id: Arc<Mutex<u64>>,
}

impl ClipboardHandle {
    pub fn start(notify_redraw: Option<Arc<dyn Fn() + Send + Sync>>) -> Self {
        let state = Arc::new(Mutex::new(ClipboardSnapshot::default()));
        let last_seq = Arc::new(Mutex::new(0u32));
        let next_id = Arc::new(Mutex::new(1u64));

        let state_bg = state.clone();
        let seq_bg = last_seq.clone();
        let id_bg = next_id.clone();

        std::thread::Builder::new()
            .name("clipboard-worker".into())
            .spawn(move || loop {
                let seq = unsafe { GetClipboardSequenceNumber() };
                let changed = {
                    let mut g = seq_bg.lock().unwrap();
                    if seq != *g {
                        *g = seq;
                        true
                    } else {
                        false
                    }
                };
                if changed {
                    if let Some(text) = read_clipboard_text() {
                        let trimmed = text.trim();
                        if !trimmed.is_empty() && trimmed.len() <= 8192 {
                            let mut snap = state_bg.lock().unwrap();
                            let id = {
                                let mut nid = id_bg.lock().unwrap();
                                let cur = *nid;
                                *nid += 1;
                                cur
                            };
                            push_entry(&mut snap, id, text);
                            drop(snap);
                            if let Some(ref cb) = notify_redraw {
                                cb();
                            }
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(400));
            })
            .ok();

        Self {
            state,
            last_seq,
            next_id,
        }
    }

    #[cfg(test)]
    pub fn mock() -> Self {
        let mut snap = ClipboardSnapshot::default();
        push_entry(&mut snap, 1, "cargo build --release".into());
        push_entry(&mut snap, 2, "https://github.com/efetemel".into());
        Self {
            state: Arc::new(Mutex::new(snap)),
            last_seq: Arc::new(Mutex::new(0)),
            next_id: Arc::new(Mutex::new(3)),
        }
    }

    pub fn snapshot(&self) -> ClipboardSnapshot {
        self.state.lock().unwrap().clone()
    }

    pub fn copy_entry(&self, id: u64) {
        let text = {
            let mut snap = self.state.lock().unwrap();
            snap.copied_id = Some(id);
            snap.items.iter().find(|e| e.id == id).map(|e| e.text.clone())
        };
        if let Some(t) = text {
            if write_clipboard_text(&t) {
                let seq = unsafe { GetClipboardSequenceNumber() };
                *self.last_seq.lock().unwrap() = seq;
            }
        }
    }

    pub fn toggle_pin(&self, id: u64) {
        let mut snap = self.state.lock().unwrap();
        if let Some(e) = snap.items.iter_mut().find(|e| e.id == id) {
            e.pinned = !e.pinned;
        }
        snap.items.sort_by_key(|e| !e.pinned);
    }

    pub fn clear_unpinned(&self) {
        let mut snap = self.state.lock().unwrap();
        snap.items.retain(|e| e.pinned);
        snap.copied_id = None;
    }
}

fn push_entry(snap: &mut ClipboardSnapshot, id: u64, text: String) {
    let was_pinned = snap
        .items
        .iter()
        .find(|e| e.text == text)
        .map(|e| e.pinned)
        .unwrap_or(false);
    snap.items.retain(|e| e.text != text);

    let preview: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(54)
        .collect();

    let entry = ClipboardEntry {
        id,
        text,
        preview,
        time_label: Local::now().format("%H:%M").to_string(),
        pinned: was_pinned,
    };
    snap.items.insert(0, entry);
    snap.items.sort_by_key(|e| !e.pinned);
    if snap.items.len() > MAX_CLIPBOARD_ITEMS {
        snap.items.truncate(MAX_CLIPBOARD_ITEMS);
    }
    snap.copied_id = None;
}

fn read_clipboard_text() -> Option<String> {
    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let result = (|| {
            let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
            let hglobal = HGLOBAL(handle.0);
            let max_u16 = (GlobalSize(hglobal) / std::mem::size_of::<u16>()).min(8192);
            if max_u16 == 0 {
                return None;
            }
            let ptr = GlobalLock(hglobal) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0usize;
            while len < max_u16 && *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let s = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(hglobal);
            Some(s)
        })();
        let _ = CloseClipboard();
        result
    }
}

pub fn write_clipboard_text(text: &str) -> bool {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let byte_len = wide.len() * std::mem::size_of::<u16>();

    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let ok = (|| {
            let _ = EmptyClipboard();
            let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len).ok()?;
            let ptr = GlobalLock(hmem) as *mut u16;
            if ptr.is_null() {
                let _ = GlobalFree(hmem);
                return None;
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(hmem);
            if SetClipboardData(CF_UNICODETEXT, HANDLE(hmem.0)).is_err() {
                let _ = GlobalFree(hmem);
                return None;
            }
            Some(())
        })()
        .is_some();
        let _ = CloseClipboard();
        ok
    }
}

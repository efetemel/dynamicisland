use crate::providers::clipboard::write_clipboard_text;
use std::sync::{Arc, Mutex};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetSystemMetrics, LoadCursorW, PostQuitMessage, RegisterClassW, SetForegroundWindow,
    SetLayeredWindowAttributes, ShowWindow, TranslateMessage, IDC_CROSS, LWA_ALPHA, MSG,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_HIDE,
    SW_SHOW, WM_KEYDOWN, WM_LBUTTONDOWN, WM_RBUTTONDOWN, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

#[derive(Debug, Clone)]
pub struct PickedColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub hex: String,
    pub rgb_css: String,
}

impl PickedColor {
    pub fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self {
            r,
            g,
            b,
            hex: format!("#{:02X}{:02X}{:02X}", r, g, b),
            rgb_css: format!("rgb({}, {}, {})", r, g, b),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ColorPickerSnapshot {
    pub current: Option<PickedColor>,
    pub history: Vec<PickedColor>,
    pub copied_label: String,
}

#[derive(Clone)]
pub struct ColorPickerHandle {
    state: Arc<Mutex<ColorPickerSnapshot>>,
}

impl ColorPickerHandle {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(ColorPickerSnapshot::default())),
        }
    }

    #[cfg(test)]
    pub fn mock() -> Self {
        let h = Self::new();
        h.record_rgb(124, 58, 237);
        h
    }

    pub fn snapshot(&self) -> ColorPickerSnapshot {
        self.state.lock().unwrap().clone()
    }

    pub fn record_rgb(&self, r: u8, g: u8, b: u8) {
        let c = PickedColor::from_rgb(r, g, b);
        let hex = c.hex.clone();
        {
            let mut s = self.state.lock().unwrap();
            s.history.retain(|x| x.hex != c.hex);
            s.history.insert(0, c.clone());
            s.history.truncate(6);
            s.current = Some(c);
            s.copied_label = format!("{} kopyalandı", hex);
        }
        write_clipboard_text(&hex);
    }

    pub fn copy_hex(&self) {
        let hex = {
            let mut s = self.state.lock().unwrap();
            let h = s.current.as_ref().map(|c| c.hex.clone());
            if let Some(ref val) = h {
                s.copied_label = format!("{} kopyalandı", val);
            }
            h
        };
        if let Some(h) = hex {
            write_clipboard_text(&h);
        }
    }

    pub fn copy_rgb(&self) {
        let rgb = {
            let mut s = self.state.lock().unwrap();
            let v = s.current.as_ref().map(|c| c.rgb_css.clone());
            if v.is_some() {
                s.copied_label = "RGB kopyalandı".to_string();
            }
            v
        };
        if let Some(v) = rgb {
            write_clipboard_text(&v);
        }
    }

    pub fn select_history(&self, idx: usize) {
        let hex = {
            let mut s = self.state.lock().unwrap();
            if let Some(c) = s.history.get(idx).cloned() {
                let h = c.hex.clone();
                s.current = Some(c);
                s.copied_label = format!("{} kopyalandı", h);
                Some(h)
            } else {
                None
            }
        };
        if let Some(h) = hex {
            write_clipboard_text(&h);
        }
    }
}

static PICK_RESULT: Mutex<Option<(u8, u8, u8)>> = Mutex::new(None);

/// Opens an invisible full-virtual-screen crosshair overlay; left-click samples exact pixel RGB,
/// right-click or ESC cancels cleanly.
pub fn pick_screen_color_interactive() -> Option<(u8, u8, u8)> {
    *PICK_RESULT.lock().unwrap() = None;

    unsafe {
        let hinstance = GetModuleHandleW(None).ok()?;
        let cls = w!("DynamicIslandColorEyedropper");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(eyedropper_wnd_proc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
            lpszClassName: cls,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1920);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1080);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            cls,
            w!("Color Picker"),
            WS_POPUP,
            vx,
            vy,
            vw,
            vh,
            None,
            None,
            hinstance,
            None,
        )
        .ok()?;

        // Alpha=1 makes the overlay visually invisible while still capturing the click & crosshair
        let _ = SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), 1, LWA_ALPHA);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = DestroyWindow(hwnd);
    }

    PICK_RESULT.lock().unwrap_or_else(|e| e.into_inner()).take()
}

unsafe extern "system" fn eyedropper_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt).is_ok() {
                // Hide the alpha=1 overlay briefly so GetPixel reads the true underlying color (#FFFFFF, not #FEFEFE)
                let _ = ShowWindow(hwnd, SW_HIDE);
                let hdc = GetDC(None);
                let cr = GetPixel(hdc, pt.x, pt.y);
                let _ = ReleaseDC(None, hdc);
                if cr.0 != 0xFFFF_FFFF {
                    let raw = cr.0;
                    let r = (raw & 0xFF) as u8;
                    let g = ((raw >> 8) & 0xFF) as u8;
                    let b = ((raw >> 16) & 0xFF) as u8;
                    *PICK_RESULT.lock().unwrap_or_else(|e| e.into_inner()) = Some((r, g, b));
                }
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == VK_ESCAPE.0 as usize {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picked_color_formats_hex_and_rgb() {
        let c = PickedColor::from_rgb(124, 58, 237);
        assert_eq!(c.hex, "#7C3AED");
        assert_eq!(c.rgb_css, "rgb(124, 58, 237)");
    }
}

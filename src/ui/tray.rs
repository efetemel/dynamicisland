use crate::config::i18n::I18n;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, LoadIconW, PostMessageW,
    SetForegroundWindow, TrackPopupMenu, HICON, IDI_APPLICATION, MF_SEPARATOR, MF_STRING,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_APP, WM_NULL,
};

pub fn load_app_icon() -> HICON {
    unsafe {
        if let Ok(hinst) = GetModuleHandleW(None) {
            if let Ok(icon) = LoadIconW(hinst, PCWSTR(1 as *const u16)) {
                return icon;
            }
        }
        LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
    }
}

pub const WM_TRAY_ICON: u32 = WM_APP + 10;
pub const CMD_TRAY_SETTINGS: usize = 1001;
pub const CMD_TRAY_TOGGLE: usize = 1002;
pub const CMD_TRAY_RELOAD_PLUGINS: usize = 1003;
pub const CMD_TRAY_EXIT: usize = 1004;

pub struct TrayIcon {
    hwnd: HWND,
    id: u32,
}

impl TrayIcon {
    pub fn new(hwnd: HWND, tooltip: &str) -> Self {
        let id = 1;
        unsafe {
            let mut nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: id,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                uCallbackMessage: WM_TRAY_ICON,
                hIcon: load_app_icon(),
                ..Default::default()
            };
            let wide: Vec<u16> = tooltip.encode_utf16().take(127).collect();
            for (i, ch) in wide.iter().enumerate() {
                nid.szTip[i] = *ch;
            }
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        }
        Self { hwnd, id }
    }

    pub fn show_menu(&self, i18n: &I18n) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_TRAY_SETTINGS,
                &HSTRING::from(i18n.t("tray_settings")),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_TRAY_TOGGLE,
                &HSTRING::from(i18n.t("tray_toggle")),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_TRAY_RELOAD_PLUGINS,
                &HSTRING::from(i18n.t("tray_reload_plugins")),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_TRAY_EXIT,
                &HSTRING::from(i18n.t("tray_exit")),
            );

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            // KB135788: ensure menu dismisses cleanly on subsequent clicks outside
            let _ = PostMessageW(self.hwnd, WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        unsafe {
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: self.id,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }
}

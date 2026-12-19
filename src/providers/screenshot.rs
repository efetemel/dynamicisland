use chrono::Local;
use std::path::PathBuf;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{
    GlobalFree, COLORREF, GENERIC_WRITE, HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
    DeleteObject, DrawTextW, EndPaint, FillRect, FrameRect, GetDC, GetDIBits, InvalidateRect,
    ReleaseDC, SelectObject, SetBkMode, SetTextColor, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, DT_CENTER, DT_SINGLELINE, DT_VCENTER, PAINTSTRUCT, SRCCOPY,
    TRANSPARENT,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICImagingFactory, WICBitmapEncoderNoCache,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW, LoadCursorW, RegisterClassW, SetForegroundWindow,
    SetWindowLongPtrW, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA,
    IDC_CROSS, MSG, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SW_SHOW, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONDOWN, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

const CF_DIB: u32 = 8;
const SELECTOR_CLASS: PCWSTR = w!("DynamicIslandRegionSelector");

#[derive(Debug, Clone)]
pub struct CapturedImage {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>, // top-down 32bpp BGRA
}

impl CapturedImage {
    pub fn crop(&self, x: u32, y: u32, w: u32, h: u32) -> Option<Self> {
        if w == 0 || h == 0 || x >= self.width || y >= self.height {
            return None;
        }
        let cw = w.min(self.width - x);
        let ch = h.min(self.height - y);
        if cw == 0 || ch == 0 {
            return None;
        }
        let mut out = vec![0u8; (cw as usize) * (ch as usize) * 4];
        let src_stride = (self.width as usize) * 4;
        let dst_stride = (cw as usize) * 4;
        for row in 0..(ch as usize) {
            let src_off = ((y as usize) + row) * src_stride + (x as usize) * 4;
            let dst_off = row * dst_stride;
            out[dst_off..dst_off + dst_stride]
                .copy_from_slice(&self.bgra[src_off..src_off + dst_stride]);
        }
        Some(Self {
            width: cw,
            height: ch,
            bgra: out,
        })
    }
}

#[derive(Debug, Clone)]
pub struct ScreenshotResult {
    pub image: CapturedImage,
    pub saved_path: Option<PathBuf>,
    pub copied: bool,
    pub timestamp: String,
}

pub fn screenshots_dir() -> PathBuf {
    let base = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let pic_ss = base.join("Pictures").join("Screenshots");
    if std::fs::create_dir_all(&pic_ss).is_ok() {
        return pic_ss;
    }
    let fallback = base.join("Screenshots");
    let _ = std::fs::create_dir_all(&fallback);
    fallback
}

pub fn capture_rect(left: i32, top: i32, width: i32, height: i32) -> Option<CapturedImage> {
    if width <= 0 || height <= 0 {
        return None;
    }
    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.0.is_null() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bmp = CreateCompatibleBitmap(screen_dc, width, height);
        let old = SelectObject(mem_dc, bmp);

        let ok = BitBlt(mem_dc, 0, 0, width, height, screen_dc, left, top, SRCCOPY).is_ok();

        let mut bgra = vec![0u8; (width as usize) * (height as usize) * 4];
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let lines = if ok {
            GetDIBits(
                mem_dc,
                bmp,
                0,
                height as u32,
                Some(bgra.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };

        SelectObject(mem_dc, old);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);

        if lines == 0 {
            return None;
        }

        // Force opaque alpha channel
        for px in bgra.chunks_exact_mut(4) {
            px[3] = 0xFF;
        }

        Some(CapturedImage {
            width: width as u32,
            height: height as u32,
            bgra,
        })
    }
}

pub fn capture_monitor(mon: RECT) -> Option<CapturedImage> {
    capture_rect(mon.left, mon.top, mon.right - mon.left, mon.bottom - mon.top)
}

pub fn capture_virtual_screen() -> Option<(CapturedImage, i32, i32)> {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        let img = capture_rect(vx, vy, vw, vh)?;
        Some((img, vx, vy))
    }
}

pub fn save_png_to_path(img: &CapturedImage, path: &std::path::Path) -> Result<(), String> {
    let path_w = HSTRING::from(path.to_string_lossy().as_ref());

    unsafe {
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("CoCreateInstance: {e}"))?;
        let stream = wic
            .CreateStream()
            .map_err(|e| format!("CreateStream: {e}"))?;
        stream
            .InitializeFromFilename(&path_w, GENERIC_WRITE.0)
            .map_err(|e| format!("InitializeFromFilename: {e}"))?;

        let encoder = wic
            .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
            .map_err(|e| format!("CreateEncoder: {e}"))?;
        encoder
            .Initialize(&stream, WICBitmapEncoderNoCache)
            .map_err(|e| format!("Encoder::Initialize: {e}"))?;

        let mut frame = None;
        let mut props = None;
        encoder
            .CreateNewFrame(&mut frame, &mut props)
            .map_err(|e| format!("CreateNewFrame: {e}"))?;
        let frame = frame.ok_or_else(|| "frame was None".to_string())?;
        frame
            .Initialize(props.as_ref())
            .map_err(|e| format!("Frame::Initialize: {e}"))?;
        frame
            .SetSize(img.width, img.height)
            .map_err(|e| format!("SetSize: {e}"))?;
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame
            .SetPixelFormat(&mut fmt)
            .map_err(|e| format!("SetPixelFormat: {e}"))?;
        let stride = img.width * 4;
        frame
            .WritePixels(img.height, stride, &img.bgra)
            .map_err(|e| format!("WritePixels: {e}"))?;
        frame.Commit().map_err(|e| format!("Frame::Commit: {e}"))?;
        encoder
            .Commit()
            .map_err(|e| format!("Encoder::Commit: {e}"))?;
    }

    Ok(())
}

pub fn save_png(img: &CapturedImage) -> Option<PathBuf> {
    let dir = screenshots_dir();
    let filename = format!("DynamicIsland_{}.png", Local::now().format("%Y%m%d_%H%M%S"));
    let path = dir.join(filename);
    match save_png_to_path(img, &path) {
        Ok(()) => Some(path),
        Err(_) => {
            let _ = std::fs::remove_file(&path);
            None
        }
    }
}

pub fn copy_to_clipboard(img: &CapturedImage) -> bool {
    let hdr_size = std::mem::size_of::<BITMAPINFOHEADER>();
    let stride = (img.width as usize) * 4;
    let pixel_bytes = stride * (img.height as usize);
    let total = hdr_size + pixel_bytes;

    unsafe {
        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, total) else {
            return false;
        };
        let ptr = GlobalLock(hmem) as *mut u8;
        if ptr.is_null() {
            let _ = GlobalFree(hmem);
            return false;
        }

        let hdr = BITMAPINFOHEADER {
            biSize: hdr_size as u32,
            biWidth: img.width as i32,
            biHeight: img.height as i32, // bottom-up DIB for maximum clipboard compatibility
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: pixel_bytes as u32,
            ..Default::default()
        };
        std::ptr::copy_nonoverlapping(&hdr as *const _ as *const u8, ptr, hdr_size);

        let dst_pixels = std::slice::from_raw_parts_mut(ptr.add(hdr_size), pixel_bytes);
        for row in 0..(img.height as usize) {
            let src_row = (img.height as usize - 1 - row) * stride;
            let dst_row = row * stride;
            dst_pixels[dst_row..dst_row + stride]
                .copy_from_slice(&img.bgra[src_row..src_row + stride]);
        }
        let _ = GlobalUnlock(hmem);

        if OpenClipboard(None).is_err() {
            let _ = GlobalFree(hmem);
            return false;
        }
        let _ = EmptyClipboard();
        let ok = SetClipboardData(CF_DIB, HANDLE(hmem.0)).is_ok();
        let _ = CloseClipboard();
        if !ok {
            let _ = GlobalFree(hmem);
        }
        ok
    }
}

// ============================================================================
// Interactive Full-Virtual-Screen Region Selector Overlay
// ============================================================================

struct SelectorState {
    width: i32,
    height: i32,
    bright: Vec<u8>,
    dimmed: Vec<u8>,
    dragging: bool,
    start_x: i32,
    start_y: i32,
    cur_x: i32,
    cur_y: i32,
    done: bool,
    result: Option<(u32, u32, u32, u32)>,
}

impl SelectorState {
    fn selection_rect(&self) -> Option<(i32, i32, i32, i32)> {
        if !self.dragging {
            return None;
        }
        let x1 = self.start_x.min(self.cur_x).clamp(0, self.width);
        let y1 = self.start_y.min(self.cur_y).clamp(0, self.height);
        let x2 = self.start_x.max(self.cur_x).clamp(0, self.width);
        let y2 = self.start_y.max(self.cur_y).clamp(0, self.height);
        Some((x1, y1, x2, y2))
    }
}

pub fn select_region_interactive(
    bg: &CapturedImage,
    vx: i32,
    vy: i32,
) -> Option<(u32, u32, u32, u32)> {
    let mut dimmed = bg.bgra.clone();
    for px in dimmed.chunks_exact_mut(4) {
        px[0] = ((px[0] as u16 * 122) >> 8) as u8;
        px[1] = ((px[1] as u16 * 122) >> 8) as u8;
        px[2] = ((px[2] as u16 * 122) >> 8) as u8;
        px[3] = 0xFF;
    }

    let mut state = Box::new(SelectorState {
        width: bg.width as i32,
        height: bg.height as i32,
        bright: bg.bgra.clone(),
        dimmed,
        dragging: false,
        start_x: 0,
        start_y: 0,
        cur_x: 0,
        cur_y: 0,
        done: false,
        result: None,
    });

    unsafe {
        let hinst = GetModuleHandleW(None).ok()?;
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(selector_wnd_proc),
            hInstance: hinst.into(),
            hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
            lpszClassName: SELECTOR_CLASS,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            SELECTOR_CLASS,
            w!(""),
            WS_POPUP | WS_VISIBLE,
            vx,
            vy,
            bg.width as i32,
            bg.height as i32,
            None,
            None,
            hinst,
            None,
        )
        .ok()?;

        let ptr: *mut SelectorState = &mut *state;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(hwnd, None, false);

        let mut msg = MSG::default();
        while !state.done && GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        let _ = DestroyWindow(hwnd);
    }

    state.result
}

unsafe extern "system" fn selector_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SelectorState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_LBUTTONDOWN => {
            st.dragging = true;
            st.start_x = (lparam.0 & 0xFFFF) as i16 as i32;
            st.start_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            st.cur_x = st.start_x;
            st.cur_y = st.start_y;
            let _ = SetCapture(hwnd);
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if st.dragging {
                st.cur_x = (lparam.0 & 0xFFFF) as i16 as i32;
                st.cur_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if st.dragging {
                let _ = ReleaseCapture();
                st.cur_x = (lparam.0 & 0xFFFF) as i16 as i32;
                st.cur_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                if let Some((x1, y1, x2, y2)) = st.selection_rect() {
                    let w = (x2 - x1) as u32;
                    let h = (y2 - y1) as u32;
                    if w >= 6 && h >= 6 {
                        st.result = Some((x1 as u32, y1 as u32, w, h));
                    }
                }
                st.dragging = false;
                st.done = true;
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            if st.dragging {
                let _ = ReleaseCapture();
            }
            st.result = None;
            st.done = true;
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == 0x1B {
                if st.dragging {
                    let _ = ReleaseCapture();
                }
                st.result = None;
                st.done = true;
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);

            // Double-buffered paint for zero flicker
            let mem_dc = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, st.width, st.height);
            let old_bmp = SelectObject(mem_dc, bmp);

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: st.width,
                    biHeight: -st.height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            // 1. Draw dimmed desktop
            StretchDIBits(
                mem_dc,
                0,
                0,
                st.width,
                st.height,
                0,
                0,
                st.width,
                st.height,
                Some(st.dimmed.as_ptr() as *const _),
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );

            // 2. Draw bright selection interior + crisp border + live WxH badge
            if let Some((x1, y1, x2, y2)) = st.selection_rect() {
                let sw = x2 - x1;
                let sh = y2 - y1;
                if sw > 1 && sh > 1 {
                    StretchDIBits(
                        mem_dc,
                        x1,
                        y1,
                        sw,
                        sh,
                        x1,
                        st.height - y2,
                        sw,
                        sh,
                        Some(st.bright.as_ptr() as *const _),
                        &bmi,
                        DIB_RGB_COLORS,
                        SRCCOPY,
                    );

                    let border_brush = CreateSolidBrush(COLORREF(0x00E8A938)); // #38A9E8 BGR
                    let r1 = RECT {
                        left: x1,
                        top: y1,
                        right: x2,
                        bottom: y2,
                    };
                    let r2 = RECT {
                        left: x1 + 1,
                        top: y1 + 1,
                        right: x2 - 1,
                        bottom: y2 - 1,
                    };
                    FrameRect(mem_dc, &r1, border_brush);
                    FrameRect(mem_dc, &r2, border_brush);
                    let _ = DeleteObject(border_brush);

                    // Size badge (W × H)
                    let label = format!("{} × {}", sw, sh);
                    let mut wide: Vec<u16> = label.encode_utf16().collect();
                    let pill_w = 94;
                    let pill_h = 24;
                    let py = if y1 >= pill_h + 8 {
                        y1 - pill_h - 6
                    } else {
                        y1 + 8
                    };
                    let px = x1.clamp(6, (st.width - pill_w - 6).max(6));
                    let pill_rc = RECT {
                        left: px,
                        top: py,
                        right: px + pill_w,
                        bottom: py + pill_h,
                    };
                    let pill_bg = CreateSolidBrush(COLORREF(0x00161412));
                    let _ = FillRect(mem_dc, &pill_rc, pill_bg);
                    let _ = DeleteObject(pill_bg);
                    let pill_border = CreateSolidBrush(COLORREF(0x00E8A938));
                    let _ = FrameRect(mem_dc, &pill_rc, pill_border);
                    let _ = DeleteObject(pill_border);

                    SetBkMode(mem_dc, TRANSPARENT);
                    SetTextColor(mem_dc, COLORREF(0x00F7F5F4));
                    let mut text_rc = pill_rc;
                    DrawTextW(
                        mem_dc,
                        &mut wide,
                        &mut text_rc,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                }
            }

            let _ = BitBlt(hdc, 0, 0, st.width, st.height, mem_dc, 0, 0, SRCCOPY);

            SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(bmp);
            let _ = DeleteDC(mem_dc);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_extracts_exact_region() {
        let mut bgra = vec![0u8; 4 * 4 * 4];
        // Pixel at (2, 1) -> red = 0xAA
        let idx = (1 * 4 + 2) * 4;
        bgra[idx + 2] = 0xAA;
        bgra[idx + 3] = 0xFF;

        let img = CapturedImage {
            width: 4,
            height: 4,
            bgra,
        };
        let cropped = img.crop(2, 1, 2, 2).unwrap();
        assert_eq!(cropped.width, 2);
        assert_eq!(cropped.height, 2);
        assert_eq!(cropped.bgra[2], 0xAA);
        assert_eq!(cropped.bgra[3], 0xFF);
    }

    #[test]
    fn save_png_writes_valid_png_file() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
        }
        let mut bgra = vec![0u8; 16 * 16 * 4];
        for px in bgra.chunks_exact_mut(4) {
            px[0] = 0xE8;
            px[1] = 0xA9;
            px[2] = 0x38;
            px[3] = 0xFF;
        }
        let img = CapturedImage {
            width: 16,
            height: 16,
            bgra,
        };
        let path = std::env::temp_dir().join("dynamic_island_test_ss.png");
        let _ = std::fs::remove_file(&path);
        save_png_to_path(&img, &path).expect("save_png_to_path failed");
        let bytes = std::fs::read(&path).expect("read png");
        let _ = std::fs::remove_file(&path);
        assert!(bytes.len() > 32, "PNG should be non-empty, got {} bytes", bytes.len());
        assert_eq!(&bytes[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    }
}

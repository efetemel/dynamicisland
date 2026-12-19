use crate::config::i18n::I18n;
use crate::config::theme::{Color, ColorMode, ThemePalette, ThemePreset, ACCENT_SWATCHES};
use crate::config::{
    AnimationProfile, AppConfig, DisplayMode, GreetingMode, IslandTab, TabTransition, TempUnit,
};
use crate::plugins::PluginManager;
use crate::providers::updater::{UpdateState, UpdaterHandle, APP_VERSION};
use crate::ui::d2d::{rect, D2DRenderer, TextAlign, TextStyle};
use crate::ui::icons;
use std::sync::Arc;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_MAINWINDOW,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::ValidateRect;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetSystemMetrics,
    GetWindowLongPtrW, LoadCursorW, PostMessageW, RegisterClassW, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, CS_HREDRAW, CS_VREDRAW,
    GWLP_USERDATA, IDC_ARROW, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOW,
    SW_SHOWNORMAL, WM_APP, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_DPICHANGED,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_PAINT, WM_SIZE, WNDCLASSW, WS_CAPTION, WS_EX_NOREDIRECTIONBITMAP, WS_MINIMIZEBOX,
    WS_SYSMENU, WS_VISIBLE,
};

const SETTINGS_CLASS: PCWSTR = w!("DynamicIslandSettingsWindow");
const WM_APP_UPDATER_REDRAW: u32 = WM_APP + 5;

const CITY_PRESETS: &[&str] = &[
    "Istanbul",
    "Ankara",
    "Izmir",
    "Bursa",
    "Antalya",
    "Samsun",
    "Adana",
    "Adiyaman",
    "Afyonkarahisar",
    "Agri",
    "Aksaray",
    "Amasya",
    "Ardahan",
    "Artvin",
    "Aydin",
    "Balikesir",
    "Bartin",
    "Batman",
    "Bayburt",
    "Bilecik",
    "Bingol",
    "Bitlis",
    "Bolu",
    "Burdur",
    "Canakkale",
    "Cankiri",
    "Corum",
    "Denizli",
    "Diyarbakir",
    "Duzce",
    "Edirne",
    "Elazig",
    "Erzincan",
    "Erzurum",
    "Eskisehir",
    "Gaziantep",
    "Giresun",
    "Gumushane",
    "Hakkari",
    "Hatay",
    "Igdir",
    "Isparta",
    "Kahramanmaras",
    "Karabuk",
    "Karaman",
    "Kars",
    "Kastamonu",
    "Kayseri",
    "Kilis",
    "Kirikkale",
    "Kirklareli",
    "Kirsehir",
    "Kocaeli",
    "Konya",
    "Kutahya",
    "Malatya",
    "Manisa",
    "Mardin",
    "Mersin",
    "Mugla",
    "Mus",
    "Nevsehir",
    "Nigde",
    "Ordu",
    "Osmaniye",
    "Rize",
    "Sakarya",
    "Sanliurfa",
    "Siirt",
    "Sinop",
    "Sirnak",
    "Sivas",
    "Tekirdag",
    "Tokat",
    "Trabzon",
    "Tunceli",
    "Usak",
    "Van",
    "Yalova",
    "Yozgat",
    "Zonguldak",
    "London",
    "Berlin",
    "Paris",
    "Amsterdam",
    "New York",
    "Tokyo",
];

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (
        ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

fn rgb_to_hsv(c: Color) -> (f32, f32, f32) {
    let max_c = c.r.max(c.g).max(c.b);
    let min_c = c.r.min(c.g).min(c.b);
    let delta = max_c - min_c;
    let h = if delta < 0.0001 {
        0.0
    } else if (max_c - c.r).abs() < 0.0001 {
        60.0 * (((c.g - c.b) / delta).rem_euclid(6.0))
    } else if (max_c - c.g).abs() < 0.0001 {
        60.0 * (((c.b - c.r) / delta) + 2.0)
    } else {
        60.0 * (((c.r - c.g) / delta) + 4.0)
    };
    let s = if max_c > 0.0001 { delta / max_c } else { 0.0 };
    (h.rem_euclid(360.0), s.clamp(0.0, 1.0), max_c.clamp(0.0, 1.0))
}

fn build_sv_bitmap(renderer: &D2DRenderer, hue: f32) -> Option<ID2D1Bitmap1> {
    let w = 192u32;
    let h = 104u32;
    let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
    for y in 0..h {
        let v = 1.0 - (y as f32 / (h - 1) as f32);
        for x in 0..w {
            let s = x as f32 / (w - 1) as f32;
            let (r, g, b) = hsv_to_rgb(hue, s, v);
            let off = ((y * w + x) * 4) as usize;
            bgra[off] = b;
            bgra[off + 1] = g;
            bgra[off + 2] = r;
            bgra[off + 3] = 255;
        }
    }
    renderer.create_bitmap_from_bgra(w, h, &bgra)
}

fn build_hue_bitmap(renderer: &D2DRenderer) -> Option<ID2D1Bitmap1> {
    let w = 192u32;
    let h = 14u32;
    let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
    for x in 0..w {
        let hue = (x as f32 / (w - 1) as f32) * 360.0;
        let (r, g, b) = hsv_to_rgb(hue, 1.0, 1.0);
        for y in 0..h {
            let off = ((y * w + x) * 4) as usize;
            bgra[off] = b;
            bgra[off + 1] = g;
            bgra[off + 2] = r;
            bgra[off + 3] = 255;
        }
    }
    renderer.create_bitmap_from_bgra(w, h, &bgra)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCategory {
    General,
    Appearance,
    Animation,
    Position,
    Modules,
    Weather,
    Plugins,
    About,
}

impl SettingsCategory {
    const ALL: [SettingsCategory; 8] = [
        Self::General,
        Self::Appearance,
        Self::Animation,
        Self::Position,
        Self::Modules,
        Self::Weather,
        Self::Plugins,
        Self::About,
    ];

    fn i18n_key(&self) -> &'static str {
        match self {
            Self::General => "settings_general",
            Self::Appearance => "settings_appearance",
            Self::Animation => "settings_animation",
            Self::Position => "settings_position",
            Self::Modules => "settings_modules",
            Self::Weather => "settings_weather",
            Self::Plugins => "settings_plugins",
            Self::About => "settings_about",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextFieldFocus {
    None,
    UserName,
    CustomGreeting,
    AccentHex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SliderKind {
    Opacity,
    PillRadius,
    PanelRadius,
    BorderWidth,
    PillWidth,
    PillHeight,
    PanelWidth,
    PanelHeight,
    AnimSpeed,
    TopOffset,
    HorizontalOffset,
    HoverTriggerWidth,
    HoverOpenDelay,
    HoverCloseDelay,
    NotifPeekDuration,
}

#[derive(Debug, Clone)]
enum SettingAction {
    SelectCategory(SettingsCategory),
    FocusField(TextFieldFocus),
    SetGreetingMode(GreetingMode),
    SetLanguage(String),
    ToggleAutostart,
    OpenConfigFile,
    ResetDefaults,
    SetTheme(ThemePreset),
    SetColorMode(ColorMode),
    SetAccent(Option<String>),
    ToggleColorPicker,
    ColorSvDrag { rect: D2D_RECT_F },
    ColorHueDrag { rect: D2D_RECT_F },
    Slider {
        kind: SliderKind,
        track_left: f32,
        track_w: f32,
    },
    SetAnimProfile(AnimationProfile),
    SetTabTransition(TabTransition),
    ToggleSmoothMetrics,
    SetDisplayMode(DisplayMode),
    ToggleHideFullscreen,
    ToggleHideMaximized,
    ToggleShowSeconds,
    ToggleSystemInPill,
    ToggleMediaFilterSocial,
    ToggleMediaIgnoreBrowsers,
    ToggleSmartDefaultTab,
    CycleMonitor,
    ToggleModule(IslandTab),
    MoveModule(IslandTab, isize),
    ResetTabOrder,
    ToggleCityDropdown,
    SelectWeatherCity(String),
    SetTempUnit(TempUnit),
    TogglePlugin(String),
    MovePlugin(String, isize),
    TogglePeripheralsEnabled,
    TogglePeripheralMouse,
    TogglePeripheralHeadset,
    TogglePeripheralKeyboard,
    ReloadPlugins,
    OpenPluginsFolder,
    OpenGithub,
    ToggleAutoCheckUpdates,
    CheckUpdatesNow,
    DownloadAndInstallUpdate,
    OpenUpdateRelease(String),
}

struct HitItem {
    rect: D2D_RECT_F,
    action: SettingAction,
    in_content: bool,
}

enum ActiveDrag {
    Slider {
        kind: SliderKind,
        track_left: f32,
        track_w: f32,
    },
    ColorSv(D2D_RECT_F),
    ColorHue(D2D_RECT_F),
}

#[derive(Clone)]
struct PluginEntry {
    id: String,
    name: String,
    version: String,
    description: String,
    enabled: bool,
}

pub struct SettingsCallbackData {
    pub cfg: AppConfig,
    pub reload_plugins: bool,
    pub weather_city_changed: bool,
    pub closed: bool,
}

pub struct SettingsWindowState {
    pub hwnd: HWND,
    renderer: D2DRenderer,
    dpi_scale: f32,
    width: f32,
    height: f32,
    category: SettingsCategory,
    focus: TextFieldFocus,
    accent_hex_buf: String,
    color_picker_open: bool,
    picker_h: f32,
    picker_s: f32,
    picker_v: f32,
    cached_sv_hue: f32,
    sv_bmp: Option<ID2D1Bitmap1>,
    hue_bmp: Option<ID2D1Bitmap1>,
    city_dropdown_open: bool,
    city_dropdown_scroll: usize,
    city_dropdown_rect: D2D_RECT_F,
    reset_armed: bool,
    scroll_y: f32,
    content_height: f32,
    content_clip: D2D_RECT_F,
    hover_pos: Option<(f32, f32)>,
    active_drag: Option<ActiveDrag>,
    hits: Vec<HitItem>,
    pub cfg: AppConfig,
    pub i18n: I18n,
    plugins: Vec<PluginEntry>,
    pub monitor_count: usize,
    mica_active: bool,
    updater: UpdaterHandle,
    last_hovered_hit: Option<usize>,
    mouse_tracked: bool,
    on_change: Box<dyn Fn(SettingsCallbackData)>,
}

fn sync_titlebar_theme(hwnd: HWND, mode: ColorMode) -> bool {
    let dark = BOOL(if mode == ColorMode::Dark { 1 } else { 0 });
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const BOOL as *const _,
            std::mem::size_of::<BOOL>() as u32,
        );
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of_val(&corner) as u32,
        );
        let backdrop = DWMSBT_MAINWINDOW;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const _ as *const _,
            std::mem::size_of_val(&backdrop) as u32,
        )
        .is_ok()
    }
}

pub fn open_settings_window(
    cfg: AppConfig,
    plugins: &PluginManager,
    updater: UpdaterHandle,
    monitor_count: usize,
    on_change: Box<dyn Fn(SettingsCallbackData)>,
) -> Option<HWND> {
    unsafe {
        let hinstance = GetModuleHandleW(None).ok()?;
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(settings_wnd_proc),
            hInstance: hinstance.into(),
            hIcon: crate::ui::tray::load_app_icon(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: SETTINGS_CLASS,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let i18n = I18n::load(&cfg.language);
        let title = HSTRING::from(i18n.t("settings_title"));

        let win_w = 920;
        let win_h = 640;
        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let pos_x = ((screen_w - win_w) / 2).max(0);
        let pos_y = ((screen_h - win_h) / 2).max(0);

        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            SETTINGS_CLASS,
            &title,
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE,
            pos_x,
            pos_y,
            win_w,
            win_h,
            None,
            None,
            hinstance,
            None,
        )
        .ok()?;

        let mica_active = sync_titlebar_theme(hwnd, cfg.color_mode);

        let dpi = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
        if (dpi - 1.0).abs() > 0.01 {
            let scaled_w = (920.0 * dpi).round() as i32;
            let scaled_h = (640.0 * dpi).round() as i32;
            let sx = ((screen_w - scaled_w) / 2).max(0);
            let sy = ((screen_h - scaled_h) / 2).max(0);
            let _ = SetWindowPos(
                hwnd,
                None,
                sx,
                sy,
                scaled_w,
                scaled_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }

        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let cw = (rc.right - rc.left).max(1) as u32;
        let ch = (rc.bottom - rc.top).max(1) as u32;

        let renderer = match D2DRenderer::new(hwnd, cw, ch, dpi) {
            Ok(r) => r,
            Err(_) => {
                let _ = DestroyWindow(hwnd);
                return None;
            }
        };
        let plugin_entries = plugins
            .plugins
            .iter()
            .map(|p| PluginEntry {
                id: p.manifest.id.clone(),
                name: p.manifest.name.clone(),
                version: p.manifest.version.clone(),
                description: p.manifest.description.clone(),
                enabled: p.enabled,
            })
            .collect();

        let accent_hex_buf = cfg
            .custom_colors
            .accent
            .clone()
            .unwrap_or_default();
        let init_col = cfg
            .custom_colors
            .accent
            .as_deref()
            .and_then(Color::from_hex)
            .unwrap_or_else(|| cfg.palette().accent);
        let (ph, ps, pv) = rgb_to_hsv(init_col);
        // Lazy-create color picker bitmaps only when the user opens the color picker
        let hue_bmp = None;
        let sv_bmp = None;

        let hwnd_raw = hwnd.0 as isize;
        updater.set_settings_notify(Some(Arc::new(move || {
            let _ = PostMessageW(
                HWND(hwnd_raw as *mut _),
                WM_APP_UPDATER_REDRAW,
                WPARAM(0),
                LPARAM(0),
            );
        })));

        let state = Box::new(SettingsWindowState {
            hwnd,
            renderer,
            dpi_scale: dpi,
            width: cw as f32 / dpi,
            height: ch as f32 / dpi,
            category: SettingsCategory::General,
            focus: TextFieldFocus::None,
            accent_hex_buf,
            color_picker_open: false,
            picker_h: ph,
            picker_s: ps,
            picker_v: pv,
            cached_sv_hue: ph,
            sv_bmp,
            hue_bmp,
            city_dropdown_open: false,
            city_dropdown_scroll: 0,
            city_dropdown_rect: rect(0.0, 0.0, 0.0, 0.0),
            reset_armed: false,
            scroll_y: 0.0,
            content_height: 0.0,
            content_clip: rect(0.0, 0.0, 0.0, 0.0),
            hover_pos: None,
            active_drag: None,
            hits: Vec::new(),
            cfg,
            i18n,
            plugins: plugin_entries,
            monitor_count: monitor_count.max(1),
            mica_active,
            updater,
            last_hovered_hit: None,
            mouse_tracked: false,
            on_change,
        });

        let ptr = Box::into_raw(state);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        (*ptr).render();
        Some(hwnd)
    }
}

impl SettingsWindowState {
    fn emit(&self, reload_plugins: bool, weather_city_changed: bool, closed: bool) {
        (self.on_change)(SettingsCallbackData {
            cfg: self.cfg.clone(),
            reload_plugins,
            weather_city_changed,
            closed,
        });
    }

    fn max_scroll(&self) -> f32 {
        let viewport_h = (self.content_clip.bottom - self.content_clip.top).max(1.0);
        (self.content_height - viewport_h).max(0.0)
    }

    fn clamp_scroll(&mut self) {
        let max_s = self.max_scroll();
        self.scroll_y = self.scroll_y.clamp(0.0, max_s);
    }

    fn fluent_palette(&self) -> (ThemePalette, Color, Color) {
        let base = self.cfg.palette();
        let accent = base.accent;
        let accent_text = base.accent_text;
        if self.cfg.color_mode == ColorMode::Dark {
            // Official WinUI 3 / Fluent 2 Dark Tokens
            let p = ThemePalette {
                background: Color::from_rgba(32, 32, 32, 0.92),        // Control / fallback base
                surface: Color::from_rgba(255, 255, 255, 0.051),       // CardBackgroundFillColorDefault
                surface_hover: Color::from_rgba(255, 255, 255, 0.084), // ControlFillColorSecondary
                border: Color::from_rgba(255, 255, 255, 0.072),        // CardStrokeColorDefault
                text_primary: Color::from_rgb(255, 255, 255),          // TextFillColorPrimary
                text_secondary: Color::from_rgba(255, 255, 255, 0.72), // TextFillColorSecondary
                accent,
                accent_text,
                success: Color::from_rgb(108, 203, 95),                // SystemFillColorSuccess
                warning: Color::from_rgb(252, 225, 0),
                danger: Color::from_rgb(255, 153, 164),
                chart_down: base.chart_down,
                chart_up: base.chart_up,
            };
            let fallback_bg = Color::from_rgb(32, 32, 32);             // #202020 Win10 fallback
            let layer_bg = Color::from_rgba(58, 58, 58, 0.30);         // LayerFillColorDefault
            (p, fallback_bg, layer_bg)
        } else {
            // Official WinUI 3 / Fluent 2 Light Tokens
            let p = ThemePalette {
                background: Color::from_rgba(249, 249, 249, 0.95),
                surface: Color::from_rgba(255, 255, 255, 0.72),        // CardBackgroundFillColorDefault
                surface_hover: Color::from_rgba(0, 0, 0, 0.045),       // SubtleFillColorSecondary
                border: Color::from_rgba(0, 0, 0, 0.078),              // CardStrokeColorDefault
                text_primary: Color::from_rgba(0, 0, 0, 0.895),        // TextFillColorPrimary
                text_secondary: Color::from_rgba(0, 0, 0, 0.606),      // TextFillColorSecondary
                accent,
                accent_text,
                success: Color::from_rgb(15, 123, 15),
                warning: Color::from_rgb(157, 93, 0),
                danger: Color::from_rgb(196, 43, 28),
                chart_down: base.chart_down,
                chart_up: base.chart_up,
            };
            let fallback_bg = Color::from_rgb(243, 243, 243);
            let layer_bg = Color::from_rgba(255, 255, 255, 0.52);      // LayerFillColorDefault
            (p, fallback_bg, layer_bg)
        }
    }

    fn render(&mut self) {
        self.hits.clear();
        let i18n = self.i18n.clone();
        let island_preview_palette = self.cfg.palette();
        let (palette, fallback_bg, layer_bg) = self.fluent_palette();
        let bg = palette.background;
        let surf = palette.surface;
        let fg = palette.text_primary;
        let dim = palette.text_secondary;
        let accent = palette.accent;
        let border = palette.border;

        let side_w = 236.0;
        let content_top_pad = 6.0;
        let header_h = 62.0;
        let footer_h = 30.0;
        let clip_r = rect(
            side_w + 1.0,
            header_h + 1.0,
            (self.width - side_w - 2.0).max(100.0),
            (self.height - header_h - footer_h - 2.0).max(60.0),
        );
        self.content_clip = clip_r;

        self.renderer.begin_draw();
        // When Windows 11 Mica is active, keep canvas clear so real Mica shines through!
        if !self.mica_active {
            self.renderer
                .fill_rounded_rect(rect(0.0, 0.0, self.width, self.height), 0.0, fallback_bg);
        }

        // WinUI 3 NavigationViewContentGrid (rounded top-left layered surface)
        let content_grid = rect(
            side_w,
            content_top_pad,
            self.width - side_w + 8.0,
            self.height - content_top_pad + 8.0,
        );
        self.renderer.fill_rounded_rect(content_grid, 8.0, layer_bg);
        self.renderer
            .stroke_rounded_rect(content_grid, 8.0, 1.0, border);

        // WinUI 3 NavigationView Left Pane (transparent over live Mica)
        self.renderer.draw_text(
            i18n.t("app_name"),
            rect(18.0, 14.0, side_w - 36.0, 22.0),
            TextStyle::BodyMedium,
            fg,
            TextAlign::Left,
            true,
        );
        self.renderer.draw_text(
            &format!("v{APP_VERSION}"),
            rect(18.0, 34.0, side_w - 36.0, 14.0),
            TextStyle::Micro,
            dim,
            TextAlign::Left,
            true,
        );

        let top_cats = [
            SettingsCategory::General,
            SettingsCategory::Appearance,
            SettingsCategory::Animation,
            SettingsCategory::Position,
            SettingsCategory::Modules,
            SettingsCategory::Weather,
            SettingsCategory::Plugins,
        ];
        for (i, cat) in top_cats.iter().enumerate() {
            let cy = 60.0 + i as f32 * 40.0;
            let cr = rect(8.0, cy, side_w - 16.0, 36.0);
            let active = *cat == self.category;
            let hovered = is_hov(self.hover_pos, cr);
            if active || hovered {
                self.renderer.fill_rounded_rect(
                    cr,
                    4.0,
                    if active {
                        palette.surface_hover
                    } else {
                        palette.surface_hover.with_alpha(palette.surface_hover.a * 0.65)
                    },
                );
            }
            if active {
                // Official WinUI 3 NavigationViewItemIndicator (3x16 vertical accent pill)
                self.renderer.fill_rounded_rect(
                    rect(cr.left, cr.top + 10.0, 3.0, 16.0),
                    1.5,
                    accent,
                );
            }
            let icon_col = if active { accent } else { fg };
            let text_col = if active || hovered { fg } else { dim };
            let icon_cx = cr.left + 20.0;
            let icon_cy = cr.top + 18.0;
            match cat {
                SettingsCategory::General => icons::draw_sliders_icon(&self.renderer, icon_cx, icon_cy, 14.0, icon_col),
                SettingsCategory::Appearance => icons::draw_palette_icon(&self.renderer, icon_cx, icon_cy, 14.0, icon_col),
                SettingsCategory::Animation => icons::draw_spark_icon(&self.renderer, icon_cx, icon_cy, 14.0, icon_col),
                SettingsCategory::Position => icons::draw_monitor_icon(&self.renderer, icon_cx, icon_cy, 14.0, icon_col),
                SettingsCategory::Modules => icons::draw_grid_icon(&self.renderer, icon_cx, icon_cy, 14.0, icon_col),
                SettingsCategory::Weather => icons::draw_sun_small_icon(&self.renderer, icon_cx, icon_cy, 14.0, icon_col),
                SettingsCategory::Plugins => icons::draw_cube_icon(&self.renderer, icon_cx, icon_cy, 14.0, icon_col),
                SettingsCategory::About => icons::draw_info_icon(&self.renderer, icon_cx, icon_cy, 14.0, icon_col),
            }
            self.renderer.draw_text(
                i18n.t(cat.i18n_key()),
                rect(cr.left + 38.0, cr.top, cr.right - cr.left - 44.0, 36.0),
                if active { TextStyle::BodyMedium } else { TextStyle::Body },
                text_col,
                TextAlign::Left,
                true,
            );
            self.hits.push(HitItem {
                rect: cr,
                action: SettingAction::SelectCategory(*cat),
                in_content: false,
            });
        }

        // WinUI 3 Footer Navigation Items (pinned at bottom of NavigationView)
        let sep_y = self.height - 92.0;
        self.renderer
            .draw_line(14.0, sep_y, side_w - 14.0, sep_y, 1.0, border);

        // Pinned "About" nav item
        let about_r = rect(8.0, sep_y + 8.0, side_w - 16.0, 36.0);
        let about_act = self.category == SettingsCategory::About;
        let about_hov = is_hov(self.hover_pos, about_r);
        if about_act || about_hov {
            self.renderer.fill_rounded_rect(
                about_r,
                4.0,
                if about_act {
                    palette.surface_hover
                } else {
                    palette.surface_hover.with_alpha(palette.surface_hover.a * 0.65)
                },
            );
        }
        if about_act {
            self.renderer.fill_rounded_rect(
                rect(about_r.left, about_r.top + 10.0, 3.0, 16.0),
                1.5,
                accent,
            );
        }
        icons::draw_info_icon(
            &self.renderer,
            about_r.left + 20.0,
            about_r.top + 18.0,
            14.0,
            if about_act { accent } else { fg },
        );
        self.renderer.draw_text(
            i18n.t(SettingsCategory::About.i18n_key()),
            rect(about_r.left + 38.0, about_r.top, about_r.right - about_r.left - 44.0, 36.0),
            if about_act { TextStyle::BodyMedium } else { TextStyle::Body },
            if about_act || about_hov { fg } else { dim },
            TextAlign::Left,
            true,
        );
        self.hits.push(HitItem {
            rect: about_r,
            action: SettingAction::SelectCategory(SettingsCategory::About),
            in_content: false,
        });

        // Pinned config.toml utility item
        let cfg_r = rect(8.0, about_r.bottom + 4.0, side_w - 16.0, 34.0);
        let cfg_hov = is_hov(self.hover_pos, cfg_r);
        if cfg_hov {
            self.renderer.fill_rounded_rect(
                cfg_r,
                4.0,
                palette.surface_hover.with_alpha(palette.surface_hover.a * 0.65),
            );
        }
        self.renderer.draw_text(
            i18n.t("btn_open_config"),
            rect(cfg_r.left + 16.0, cfg_r.top, cfg_r.right - cfg_r.left - 24.0, 34.0),
            TextStyle::Caption,
            if cfg_hov { fg } else { dim },
            TextAlign::Left,
            true,
        );
        self.hits.push(HitItem {
            rect: cfg_r,
            action: SettingAction::OpenConfigFile,
            in_content: false,
        });

        // WinUI 3 Page Title (floating cleanly on the layered content grid, no underline)
        let cx = side_w + 30.0;
        let cw = (self.width - side_w - 60.0).max(260.0);
        self.renderer.draw_text(
            i18n.t(self.category.i18n_key()),
            rect(cx, 20.0, cw, 32.0),
            TextStyle::Title,
            fg,
            TextAlign::Left,
            true,
        );

        // Scrollable content area
        self.renderer.push_rect_clip(clip_r);
        let start_y = header_h + 18.0 - self.scroll_y;
        let mut y = start_y;

        match self.category {
            SettingsCategory::General => {
                y = self.draw_section_header(cx, y, i18n.t("sec_identity"), dim);
                y = self.draw_text_input_row(
                    cx,
                    y,
                    cw,
                    i18n.t("lbl_user_name"),
                    &self.cfg.user_name.clone(),
                    self.focus == TextFieldFocus::UserName,
                    TextFieldFocus::UserName,
                    None,
                    &palette,
                );

                let greet_opts = [
                    (i18n.t("greeting_mode_simple"), GreetingMode::Simple),
                    (i18n.t("greeting_mode_time"), GreetingMode::TimeOfDay),
                    (i18n.t("greeting_mode_custom"), GreetingMode::CustomOnly),
                ];
                y = self.draw_segmented_row(
                    cx,
                    y,
                    cw,
                    i18n.t("lbl_greeting_mode"),
                    &greet_opts,
                    self.cfg.greeting_mode,
                    SettingAction::SetGreetingMode,
                    &palette,
                );

                if self.cfg.greeting_mode == GreetingMode::CustomOnly {
                    y = self.draw_text_input_row(
                        cx,
                        y,
                        cw,
                        i18n.t("lbl_custom_greeting"),
                        &self.cfg.custom_greeting.clone(),
                        self.focus == TextFieldFocus::CustomGreeting,
                        TextFieldFocus::CustomGreeting,
                        None,
                        &palette,
                    );
                }

                let lang_opts = [("Türkçe", "tr"), ("English", "en")];
                let cur_lang = self.cfg.language.clone();
                y = self.draw_segmented_row(
                    cx,
                    y,
                    cw,
                    i18n.t("lbl_language"),
                    &lang_opts,
                    cur_lang.as_str(),
                    |code| SettingAction::SetLanguage(code.to_string()),
                    &palette,
                );

                y += 14.0;
                y = self.draw_section_header(cx, y, i18n.t("sec_system"), dim);
                y = self.draw_toggle_row(
                    cx,
                    y,
                    cw,
                    i18n.t("lbl_autostart"),
                    None,
                    self.cfg.autostart,
                    SettingAction::ToggleAutostart,
                    &palette,
                );

                let reset_lbl = if self.reset_armed {
                    i18n.t("btn_reset_confirm")
                } else {
                    i18n.t("btn_reset_defaults")
                };
                y = self.draw_action_card_row(
                    cx,
                    y,
                    cw,
                    i18n.t("btn_reset_defaults"),
                    reset_lbl,
                    self.reset_armed,
                    SettingAction::ResetDefaults,
                    &palette,
                );
            }

            SettingsCategory::Appearance => {
                // Live Pill Preview
                y = self.draw_section_header(cx, y, i18n.t("lbl_preview"), dim);
                self.draw_live_preview(cx, y, cw, &island_preview_palette, &i18n);
                y += 90.0;

                y = self.draw_section_header(cx, y, i18n.t("sec_theme"), dim);
                let modes = [
                    (i18n.t("mode_dark"), ColorMode::Dark),
                    (i18n.t("mode_light"), ColorMode::Light),
                ];
                y = self.draw_segmented_row(
                    cx,
                    y,
                    cw,
                    i18n.t("lbl_color_mode"),
                    &modes,
                    self.cfg.color_mode,
                    SettingAction::SetColorMode,
                    &palette,
                );

                // Theme Preset Fluent Card
                let preset_rows = (ThemePreset::ALL.len() + 1) / 2;
                let preset_card_h = 22.0 + preset_rows as f32 * 36.0;
                let preset_card = rect(cx, y, cw, preset_card_h);
                self.renderer.fill_rounded_rect(preset_card, 6.0, surf);
                self.renderer.stroke_rounded_rect(preset_card, 6.0, 1.0, border);
                self.renderer.draw_text(
                    i18n.t("lbl_theme_preset"),
                    rect(cx + 16.0, y + 12.0, 160.0, 26.0),
                    TextStyle::Body,
                    fg,
                    TextAlign::Left,
                    true,
                );
                let grid_x = cx + 190.0;
                let card_w = ((cw - 206.0 - 8.0) * 0.5).max(120.0);
                for (i, preset) in ThemePreset::ALL.iter().enumerate() {
                    let col = i % 2;
                    let row = i / 2;
                    let br = rect(
                        grid_x + col as f32 * (card_w + 8.0),
                        y + 12.0 + row as f32 * 36.0,
                        card_w,
                        30.0,
                    );
                    let active = self.cfg.theme_preset == *preset;
                    let hovered = is_hov_in_clip(self.hover_pos, br, clip_r);
                    let card_bg = if active || hovered {
                        palette.surface_hover
                    } else {
                        bg
                    };
                    self.renderer.fill_rounded_rect(br, 5.0, card_bg);
                    self.renderer.stroke_rounded_rect(
                        br,
                        5.0,
                        if active { 1.3 } else { 1.0 },
                        if active { accent } else { border },
                    );

                    let sample = ThemePalette::resolve(
                        *preset,
                        self.cfg.color_mode,
                        1.0,
                        &Default::default(),
                    );
                    let dot_y = br.top + 15.0;
                    self.renderer.fill_circle(br.left + 15.0, dot_y, 4.5, sample.accent);

                    self.renderer.draw_text(
                        i18n.t(preset.i18n_key()),
                        rect(br.left + 28.0, br.top, card_w - 34.0, 30.0),
                        if active { TextStyle::BodyMedium } else { TextStyle::Caption },
                        fg,
                        TextAlign::Left,
                        true,
                    );
                    self.hits.push(HitItem {
                        rect: br,
                        action: SettingAction::SetTheme(*preset),
                        in_content: true,
                    });
                }
                y += preset_card_h + 6.0;

                // Accent Swatches + Custom Hex + Optional HSV Picker inside one unified Fluent card
                let accent_card_h = if self.color_picker_open { 262.0 } else { 104.0 };
                let accent_card = rect(cx, y, cw, accent_card_h);
                self.renderer.fill_rounded_rect(accent_card, 6.0, surf);
                self.renderer.stroke_rounded_rect(accent_card, 6.0, 1.0, border);

                // Row 1: Swatches
                self.renderer.draw_text(
                    i18n.t("lbl_custom_accent"),
                    rect(cx + 16.0, y, 168.0, 52.0),
                    TextStyle::Body,
                    fg,
                    TextAlign::Left,
                    true,
                );
                let reset_r = rect(grid_x, y + 13.0, 50.0, 26.0);
                self.draw_button(
                    reset_r,
                    "Auto",
                    self.cfg.custom_colors.accent.is_none(),
                    false,
                    &palette,
                );
                self.hits.push(HitItem {
                    rect: reset_r,
                    action: SettingAction::SetAccent(None),
                    in_content: true,
                });
                for (i, hex) in ACCENT_SWATCHES.iter().enumerate() {
                    let sx = grid_x + 58.0 + i as f32 * 28.0;
                    let sr = rect(sx, y + 15.0, 22.0, 22.0);
                    if let Some(c) = Color::from_hex(hex) {
                        self.renderer.fill_rounded_rect(sr, 11.0, c);
                        if self.cfg.custom_colors.accent.as_deref() == Some(*hex) {
                            self.renderer.stroke_rounded_rect(sr, 11.0, 2.0, fg);
                        }
                        self.hits.push(HitItem {
                            rect: sr,
                            action: SettingAction::SetAccent(Some((*hex).to_string())),
                            in_content: true,
                        });
                    }
                }

                // Hairline divider between Row 1 and Row 2
                let div1_y = y + 52.0;
                self.renderer
                    .draw_line(accent_card.left, div1_y, accent_card.right, div1_y, 1.0, border);

                // Row 2: Custom Hex + Color Picker button
                let hex_preview = Color::from_hex(&self.accent_hex_buf).or(Some(accent));
                let pick_w = 78.0;
                self.renderer.draw_text(
                    i18n.t("lbl_custom_accent_hex"),
                    rect(cx + 16.0, div1_y, 168.0, 52.0),
                    TextStyle::Body,
                    fg,
                    TextAlign::Left,
                    true,
                );
                let hex_ir = rect(grid_x, div1_y + 11.0, (cw - 206.0 - pick_w - 8.0).max(110.0), 30.0);
                self.draw_text_box(
                    hex_ir,
                    &self.accent_hex_buf.clone(),
                    self.focus == TextFieldFocus::AccentHex,
                    hex_preview,
                    &palette,
                );
                self.hits.push(HitItem {
                    rect: hex_ir,
                    action: SettingAction::FocusField(TextFieldFocus::AccentHex),
                    in_content: true,
                });

                let pick_r = rect(hex_ir.right + 8.0, div1_y + 11.0, pick_w, 30.0);
                self.draw_button(pick_r, "", self.color_picker_open, false, &palette);
                icons::draw_palette_icon(
                    &self.renderer,
                    pick_r.left + 16.0,
                    pick_r.top + 15.0,
                    12.0,
                    if self.color_picker_open { accent } else { fg },
                );
                self.renderer.draw_text(
                    i18n.t("btn_pick_color"),
                    rect(pick_r.left + 26.0, pick_r.top, pick_w - 30.0, 30.0),
                    TextStyle::Caption,
                    fg,
                    TextAlign::Center,
                    true,
                );
                self.hits.push(HitItem {
                    rect: pick_r,
                    action: SettingAction::ToggleColorPicker,
                    in_content: true,
                });

                // Inline Custom Direct2D HSV Color Picker
                if self.color_picker_open {
                    if self.hue_bmp.is_none() {
                        self.hue_bmp = build_hue_bitmap(&self.renderer);
                    }
                    if self.sv_bmp.is_none() || (self.cached_sv_hue - self.picker_h).abs() > 0.4 {
                        self.cached_sv_hue = self.picker_h;
                        self.sv_bmp = build_sv_bitmap(&self.renderer, self.picker_h);
                    }
                    let div2_y = div1_y + 52.0;
                    self.renderer
                        .draw_line(accent_card.left, div2_y, accent_card.right, div2_y, 1.0, border);
                    let panel_x = cx + 16.0;
                    let panel_w = cw - 32.0;

                    let sv_r = rect(panel_x, div2_y + 10.0, panel_w, 102.0);
                    if let Some(bmp) = &self.sv_bmp {
                        self.renderer.draw_bitmap_stretch_rounded(bmp, sv_r, 6.0);
                    }
                    self.renderer.stroke_rounded_rect(sv_r, 6.0, 1.0, border);

                    let sx = sv_r.left + self.picker_s.clamp(0.0, 1.0) * (sv_r.right - sv_r.left);
                    let sy = sv_r.top + (1.0 - self.picker_v.clamp(0.0, 1.0)) * (sv_r.bottom - sv_r.top);
                    let (pr, pg, pb) = hsv_to_rgb(self.picker_h, self.picker_s, self.picker_v);
                    self.renderer.fill_circle(sx, sy, 6.5, Color::from_rgb(pr, pg, pb));
                    self.renderer.stroke_circle(sx, sy, 6.5, 2.0, Color::from_rgb(255, 255, 255));
                    self.renderer.stroke_circle(sx, sy, 7.8, 1.0, Color::from_rgba(0, 0, 0, 0.55));
                    self.hits.push(HitItem {
                        rect: sv_r,
                        action: SettingAction::ColorSvDrag { rect: sv_r },
                        in_content: true,
                    });

                    let hue_r = rect(panel_x, sv_r.bottom + 10.0, panel_w, 14.0);
                    if let Some(bmp) = &self.hue_bmp {
                        self.renderer.draw_bitmap_stretch_rounded(bmp, hue_r, 7.0);
                    }
                    self.renderer.stroke_rounded_rect(hue_r, 7.0, 1.0, border);
                    let hx = hue_r.left + (self.picker_h / 360.0).clamp(0.0, 1.0) * (hue_r.right - hue_r.left);
                    let hy = hue_r.top + 7.0;
                    let (hr, hg, hb) = hsv_to_rgb(self.picker_h, 1.0, 1.0);
                    self.renderer.fill_circle(hx, hy, 7.5, Color::from_rgb(hr, hg, hb));
                    self.renderer.stroke_circle(hx, hy, 7.5, 2.0, Color::from_rgb(255, 255, 255));
                    self.hits.push(HitItem {
                        rect: rect(hue_r.left - 4.0, hue_r.top - 4.0, (hue_r.right - hue_r.left) + 8.0, 22.0),
                        action: SettingAction::ColorHueDrag { rect: hue_r },
                        in_content: true,
                    });
                }
                y += accent_card_h + 20.0;

                // Geometry & Dimensions Sliders
                y = self.draw_section_header(cx, y, i18n.t("sec_geometry"), dim);
                y = self.draw_slider_row(
                    cx, y, cw, i18n.t("lbl_opacity"),
                    &format!("{:.0}%", self.cfg.opacity * 100.0),
                    (self.cfg.opacity - 0.60) / 0.40,
                    SliderKind::Opacity, &palette,
                );
                y = self.draw_slider_row(
                    cx, y, cw, i18n.t("lbl_pill_radius"),
                    &format!("{:.0} px", self.cfg.pill_corner_radius),
                    (self.cfg.pill_corner_radius - 4.0) / 24.0,
                    SliderKind::PillRadius, &palette,
                );
                y = self.draw_slider_row(
                    cx, y, cw, i18n.t("lbl_panel_radius"),
                    &format!("{:.0} px", self.cfg.panel_corner_radius),
                    (self.cfg.panel_corner_radius - 6.0) / 34.0,
                    SliderKind::PanelRadius, &palette,
                );
                y = self.draw_slider_row(
                    cx, y, cw, i18n.t("lbl_border_width"),
                    &format!("{:.1} px", self.cfg.border_width),
                    self.cfg.border_width / 3.0,
                    SliderKind::BorderWidth, &palette,
                );
                y = self.draw_slider_row(
                    cx, y, cw, i18n.t("lbl_pill_width"),
                    &format!("{:.0} px", self.cfg.pill_width),
                    (self.cfg.pill_width - 180.0) / 240.0,
                    SliderKind::PillWidth, &palette,
                );
                y = self.draw_slider_row(
                    cx, y, cw, i18n.t("lbl_pill_height"),
                    &format!("{:.0} px", self.cfg.pill_height),
                    (self.cfg.pill_height - 28.0) / 28.0,
                    SliderKind::PillHeight, &palette,
                );
                y = self.draw_slider_row(
                    cx, y, cw, i18n.t("lbl_panel_width"),
                    &format!("{:.0} px", self.cfg.panel_width),
                    (self.cfg.panel_width - 440.0) / 180.0,
                    SliderKind::PanelWidth, &palette,
                );
                y = self.draw_slider_row(
                    cx, y, cw, i18n.t("lbl_panel_height"),
                    &format!("{:.0} px", self.cfg.panel_height),
                    (self.cfg.panel_height - 240.0) / 100.0,
                    SliderKind::PanelHeight, &palette,
                );
            }

            SettingsCategory::Animation => {
                y = self.draw_section_header(cx, y, i18n.t("sec_motion"), dim);
                let prof_opts = [
                    ("Yay", AnimationProfile::Spring),
                    ("Akıcı", AnimationProfile::Smooth),
                    ("Keskin", AnimationProfile::Snappy),
                    ("Anlık", AnimationProfile::Minimal),
                ];
                y = self.draw_segmented_row(
                    cx,
                    y,
                    cw,
                    i18n.t("lbl_anim_profile"),
                    &prof_opts,
                    self.cfg.animation_profile,
                    SettingAction::SetAnimProfile,
                    &palette,
                );

                let trans_opts = [
                    (i18n.t("trans_slide"), TabTransition::Slide),
                    (i18n.t("trans_fade"), TabTransition::Fade),
                    (i18n.t("trans_scale"), TabTransition::Scale),
                ];
                y = self.draw_segmented_row(
                    cx,
                    y,
                    cw,
                    i18n.t("lbl_tab_transition"),
                    &trans_opts,
                    self.cfg.tab_transition,
                    SettingAction::SetTabTransition,
                    &palette,
                );

                y = self.draw_slider_row(
                    cx, y, cw, i18n.t("lbl_anim_speed"),
                    &format!("{:.2}x", self.cfg.animation_speed),
                    (self.cfg.animation_speed - 0.45) / 1.75,
                    SliderKind::AnimSpeed, &palette,
                );

                y = self.draw_toggle_row(
                    cx,
                    y,
                    cw,
                    i18n.t("lbl_smooth_metrics"),
                    Some(i18n.t("lbl_smooth_metrics_hint")),
                    self.cfg.smooth_metrics,
                    SettingAction::ToggleSmoothMetrics,
                    &palette,
                );
            }

            SettingsCategory::Position => {
                y = self.draw_section_header(cx, y, i18n.t("sec_placement"), dim);
                let disp_opts = [
                    (i18n.t("display_always_pill"), DisplayMode::AlwaysPill),
                    (i18n.t("display_auto_hide"), DisplayMode::AutoHide),
                    (i18n.t("display_teardrop_notch"), DisplayMode::TeardropNotch),
                ];
                y = self.draw_segmented_row(
                    cx,
                    y,
                    cw,
                    i18n.t("lbl_display_mode"),
                    &disp_opts,
                    self.cfg.display_mode,
                    SettingAction::SetDisplayMode,
                    &palette,
                );

                let mon_lbl = format!("#{} / {}", self.cfg.monitor_index + 1, self.monitor_count);
                y = self.draw_action_card_row(
                    cx,
                    y,
                    cw,
                    i18n.t("lbl_monitor"),
                    &mon_lbl,
                    false,
                    SettingAction::CycleMonitor,
                    &palette,
                );

                y = self.draw_slider_row(
                    cx, y, cw, i18n.t("lbl_top_offset"),
                    &format!("{:.0} px", self.cfg.top_offset),
                    self.cfg.top_offset / 60.0,
                    SliderKind::TopOffset, &palette,
                );
                y = self.draw_slider_row(
                    cx, y, cw, i18n.t("lbl_horizontal_offset"),
                    &format!("{:+.0} px", self.cfg.horizontal_offset),
                    (self.cfg.horizontal_offset + 240.0) / 480.0,
                    SliderKind::HorizontalOffset, &palette,
                );
                y = self.draw_slider_row(
                    cx, y, cw, i18n.t("lbl_hover_trigger_width"),
                    &format!("{:.0} px", self.cfg.hover_trigger_width),
                    (self.cfg.hover_trigger_width - 120.0) / 440.0,
                    SliderKind::HoverTriggerWidth, &palette,
                );

                y += 14.0;
                y = self.draw_section_header(cx, y, i18n.t("sec_timing"), dim);
                y = self.draw_slider_row(
                    cx, y, cw, i18n.t("lbl_hover_delay"),
                    &format!("{} ms", self.cfg.hover_open_delay_ms),
                    self.cfg.hover_open_delay_ms as f32 / 500.0,
                    SliderKind::HoverOpenDelay, &palette,
                );
                y = self.draw_slider_row(
                    cx, y, cw, i18n.t("lbl_hover_close_delay"),
                    &format!("{} ms", self.cfg.hover_close_delay_ms),
                    (self.cfg.hover_close_delay_ms as f32 - 100.0) / 1100.0,
                    SliderKind::HoverCloseDelay, &palette,
                );
                y = self.draw_slider_row(
                    cx, y, cw, i18n.t("lbl_notif_peek_duration"),
                    &format!("{} s", self.cfg.notif_peek_duration_secs),
                    (self.cfg.notif_peek_duration_secs as f32 - 2.0) / 10.0,
                    SliderKind::NotifPeekDuration, &palette,
                );

                y += 14.0;
                y = self.draw_section_header(cx, y, i18n.t("sec_visibility"), dim);
                y = self.draw_toggle_row(
                    cx, y, cw, i18n.t("lbl_hide_fullscreen"), None,
                    self.cfg.hide_in_fullscreen, SettingAction::ToggleHideFullscreen, &palette,
                );
                y = self.draw_toggle_row(
                    cx, y, cw, i18n.t("lbl_hide_maximized"), None,
                    self.cfg.hide_when_maximized, SettingAction::ToggleHideMaximized, &palette,
                );
                y = self.draw_toggle_row(
                    cx, y, cw, i18n.t("lbl_show_seconds"), None,
                    self.cfg.show_seconds, SettingAction::ToggleShowSeconds, &palette,
                );
                y = self.draw_toggle_row(
                    cx, y, cw, i18n.t("lbl_system_in_pill"), None,
                    self.cfg.show_system_in_pill, SettingAction::ToggleSystemInPill, &palette,
                );
                y = self.draw_toggle_row(
                    cx, y, cw, i18n.t("lbl_media_filter_social"),
                    Some(i18n.t("lbl_media_filter_social_hint")),
                    self.cfg.media_filter_social, SettingAction::ToggleMediaFilterSocial, &palette,
                );
                y = self.draw_toggle_row(
                    cx, y, cw, i18n.t("lbl_media_ignore_browsers"),
                    Some(i18n.t("lbl_media_ignore_browsers_hint")),
                    self.cfg.media_ignore_browsers, SettingAction::ToggleMediaIgnoreBrowsers, &palette,
                );
            }

            SettingsCategory::Modules => {
                // Opening behavior
                y = self.draw_section_header(cx, y, i18n.t("sec_tab_behavior"), dim);
                y = self.draw_toggle_row(
                    cx,
                    y,
                    cw,
                    i18n.t("lbl_smart_default_tab"),
                    Some(i18n.t("lbl_smart_default_tab_hint")),
                    self.cfg.smart_default_tab,
                    SettingAction::ToggleSmartDefaultTab,
                    &palette,
                );
                y += 14.0;

                // Active tabs in exact user order + Reset Order button
                let reset_ord_r = rect(cx + cw - 110.0, y - 4.0, 110.0, 24.0);
                self.draw_button(reset_ord_r, i18n.t("btn_reset_order"), false, false, &palette);
                self.hits.push(HitItem {
                    rect: reset_ord_r,
                    action: SettingAction::ResetTabOrder,
                    in_content: true,
                });
                y = self.draw_section_header(cx, y, i18n.t("sec_active_tabs"), dim);

                let enabled_tabs = self.cfg.enabled_tabs.clone();
                let enabled_len = enabled_tabs.len();
                for (idx, tab) in enabled_tabs.iter().copied().enumerate() {
                    let row_r = rect(cx, y, cw, 38.0);
                    self.renderer.fill_rounded_rect(row_r, 9.0, surf);
                    self.renderer.stroke_rounded_rect(row_r, 9.0, 1.0, border);

                    // Order index badge
                    let badge_r = rect(row_r.left + 10.0, y + 8.0, 22.0, 22.0);
                    self.renderer
                        .fill_rounded_rect(badge_r, 6.0, palette.surface_hover);
                    self.renderer.draw_text(
                        &format!("{}", idx + 1),
                        badge_r,
                        TextStyle::Micro,
                        dim,
                        TextAlign::Center,
                        true,
                    );

                    self.renderer.draw_text(
                        i18n.t(tab.i18n_key()),
                        rect(row_r.left + 42.0, row_r.top, 200.0, 38.0),
                        TextStyle::BodyMedium,
                        fg,
                        TextAlign::Left,
                        true,
                    );

                    let up_r = rect(row_r.right - 134.0, y + 6.0, 30.0, 26.0);
                    let dn_r = rect(row_r.right - 98.0, y + 6.0, 30.0, 26.0);
                    let can_up = idx > 0;
                    let can_dn = idx + 1 < enabled_len;

                    self.draw_order_btn(up_r, "↑", can_up, &palette);
                    self.draw_order_btn(dn_r, "↓", can_dn, &palette);
                    if can_up {
                        self.hits.push(HitItem {
                            rect: up_r,
                            action: SettingAction::MoveModule(tab, -1),
                            in_content: true,
                        });
                    }
                    if can_dn {
                        self.hits.push(HitItem {
                            rect: dn_r,
                            action: SettingAction::MoveModule(tab, 1),
                            in_content: true,
                        });
                    }

                    let sw_r = rect(row_r.right - 52.0, y + 8.0, 40.0, 22.0);
                    self.draw_switch(sw_r, true, enabled_len > 1, &palette);
                    if enabled_len > 1 {
                        self.hits.push(HitItem {
                            rect: sw_r,
                            action: SettingAction::ToggleModule(tab),
                            in_content: true,
                        });
                    }
                    y += 44.0;
                }

                // Disabled tabs section (if any)
                let disabled: Vec<IslandTab> = IslandTab::ALL
                    .iter()
                    .copied()
                    .filter(|t| !self.cfg.is_tab_enabled(*t))
                    .collect();
                if !disabled.is_empty() {
                    y += 10.0;
                    y = self.draw_section_header(cx, y, i18n.t("sec_disabled_tabs"), dim);
                    for tab in disabled {
                        let row_r = rect(cx, y, cw, 36.0);
                        self.renderer
                            .fill_rounded_rect(row_r, 4.0, surf.with_alpha(surf.a * 0.65));
                        self.renderer.draw_text(
                            i18n.t(tab.i18n_key()),
                            rect(row_r.left + 16.0, row_r.top, 200.0, 36.0),
                            TextStyle::Body,
                            dim,
                            TextAlign::Left,
                            true,
                        );
                        let sw_r = rect(row_r.right - 52.0, y + 7.0, 40.0, 22.0);
                        self.draw_switch(sw_r, false, true, &palette);
                        self.hits.push(HitItem {
                            rect: sw_r,
                            action: SettingAction::ToggleModule(tab),
                            in_content: true,
                        });
                        y += 42.0;
                    }
                }
            }

            SettingsCategory::Weather => {
                y = self.draw_section_header(cx, y, i18n.t("sec_location"), dim);

                let city_card = rect(cx, y, cw, 52.0);
                self.renderer.fill_rounded_rect(city_card, 6.0, surf);
                self.renderer.stroke_rounded_rect(city_card, 6.0, 1.0, border);
                self.renderer.draw_text(
                    i18n.t("lbl_city"),
                    rect(cx + 16.0, city_card.top, 180.0, 52.0),
                    TextStyle::Body,
                    fg,
                    TextAlign::Left,
                    true,
                );

                let dd_w = 240.0;
                let dd_x = city_card.right - 16.0 - dd_w;
                let dd_btn = rect(dd_x, city_card.top + 10.0, dd_w, 32.0);
                let dd_hov = is_hov_in_clip(self.hover_pos, dd_btn, clip_r);
                self.renderer.fill_rounded_rect(
                    dd_btn,
                    5.0,
                    if dd_hov || self.city_dropdown_open {
                        palette.surface_hover
                    } else {
                        bg
                    },
                );
                self.renderer.stroke_rounded_rect(
                    dd_btn,
                    5.0,
                    if self.city_dropdown_open { 1.3 } else { 1.0 },
                    if self.city_dropdown_open { accent } else { border },
                );
                self.renderer.draw_text(
                    &self.cfg.weather_city,
                    rect(dd_btn.left + 12.0, dd_btn.top, dd_w - 36.0, 32.0),
                    TextStyle::Body,
                    fg,
                    TextAlign::Left,
                    true,
                );
                self.renderer.draw_text(
                    if self.city_dropdown_open { "▴" } else { "▾" },
                    rect(dd_btn.right - 26.0, dd_btn.top, 20.0, 32.0),
                    TextStyle::Body,
                    dim,
                    TextAlign::Center,
                    true,
                );
                self.hits.push(HitItem {
                    rect: dd_btn,
                    action: SettingAction::ToggleCityDropdown,
                    in_content: true,
                });
                y += 58.0;

                if self.city_dropdown_open {
                    let visible_rows = 7usize;
                    let row_h = 30.0;
                    let list_h = visible_rows as f32 * row_h + 10.0;
                    let list_r = rect(dd_x, y - 2.0, dd_w, list_h);
                    self.city_dropdown_rect = list_r;
                    self.renderer.fill_rounded_rect(list_r, 6.0, surf);
                    self.renderer.stroke_rounded_rect(list_r, 6.0, 1.0, border);

                    let max_off = CITY_PRESETS.len().saturating_sub(visible_rows);
                    let start = self.city_dropdown_scroll.min(max_off);
                    for (i, city) in CITY_PRESETS
                        .iter()
                        .skip(start)
                        .take(visible_rows)
                        .enumerate()
                    {
                        let ry = list_r.top + 5.0 + i as f32 * row_h;
                        let item_r = rect(list_r.left + 6.0, ry, dd_w - 20.0, row_h - 2.0);
                        let selected = self.cfg.weather_city.eq_ignore_ascii_case(city);
                        let hov = is_hov_in_clip(self.hover_pos, item_r, clip_r);
                        if selected {
                            self.renderer.fill_rounded_rect(item_r, 5.0, palette.surface_hover);
                            self.renderer.fill_rounded_rect(
                                rect(item_r.left + 1.0, item_r.top + 6.0, 3.0, 16.0),
                                1.5,
                                accent,
                            );
                        } else if hov {
                            self.renderer.fill_rounded_rect(
                                item_r,
                                4.0,
                                palette.surface_hover.with_alpha(palette.surface_hover.a * 0.65),
                            );
                        }
                        self.renderer.draw_text(
                            city,
                            rect(item_r.left + 12.0, item_r.top, (item_r.right - item_r.left - 18.0).max(40.0), row_h - 2.0),
                            if selected {
                                TextStyle::BodyMedium
                            } else {
                                TextStyle::Body
                            },
                            fg,
                            TextAlign::Left,
                            true,
                        );
                        self.hits.push(HitItem {
                            rect: item_r,
                            action: SettingAction::SelectWeatherCity((*city).to_string()),
                            in_content: true,
                        });
                    }

                    if max_off > 0 {
                        let sb_track = list_h - 16.0;
                        let sb_thumb_h = ((visible_rows as f32 / CITY_PRESETS.len() as f32) * sb_track).clamp(22.0, sb_track);
                        let frac = start as f32 / max_off as f32;
                        let sb_y = list_r.top + 8.0 + frac * (sb_track - sb_thumb_h);
                        self.renderer.fill_rounded_rect(
                            rect(list_r.right - 8.0, sb_y, 3.5, sb_thumb_h),
                            1.75,
                            dim.with_alpha(0.42),
                        );
                    }

                    y += list_h + 6.0;
                } else {
                    self.city_dropdown_rect = rect(0.0, 0.0, 0.0, 0.0);
                }

                let unit_opts = [("°C", TempUnit::Celsius), ("°F", TempUnit::Fahrenheit)];
                y = self.draw_segmented_row(
                    cx,
                    y,
                    cw,
                    i18n.t("lbl_temp_unit"),
                    &unit_opts,
                    self.cfg.temp_unit,
                    SettingAction::SetTempUnit,
                    &palette,
                );
            }

            SettingsCategory::Plugins => {
                let open_r = rect(cx, y, 134.0, 32.0);
                let rel_r = rect(cx + 144.0, y, 108.0, 32.0);
                self.draw_button(open_r, i18n.t("plugins_open_folder"), false, false, &palette);
                self.draw_button(rel_r, i18n.t("plugins_reload"), true, false, &palette);
                self.hits.push(HitItem {
                    rect: open_r,
                    action: SettingAction::OpenPluginsFolder,
                    in_content: true,
                });
                self.hits.push(HitItem {
                    rect: rel_r,
                    action: SettingAction::ReloadPlugins,
                    in_content: true,
                });
                y += 46.0;

                if self.plugins.is_empty() {
                    self.renderer.draw_text(
                        i18n.t("plugins_empty"),
                        rect(cx, y, cw, 28.0),
                        TextStyle::Body,
                        dim,
                        TextAlign::Left,
                        true,
                    );
                    y += 36.0;
                } else {
                    let plugins_list = self.plugins.clone();
                    let p_len = plugins_list.len();
                    for (idx, p) in plugins_list.into_iter().enumerate() {
                        let is_battery = p.id == "battery-devices";
                        let show_devices = is_battery && p.enabled && self.cfg.peripherals_enabled;
                        let card_h = if show_devices { 164.0 } else { 56.0 };

                        let rr = rect(cx, y, cw, card_h);
                        self.renderer.fill_rounded_rect(rr, 10.0, surf);
                        self.renderer.stroke_rounded_rect(rr, 10.0, 1.0, border);

                        // Order index badge
                        let badge_r = rect(rr.left + 12.0, rr.top + 17.0, 22.0, 22.0);
                        self.renderer
                            .fill_rounded_rect(badge_r, 6.0, palette.surface_hover);
                        self.renderer.draw_text(
                            &format!("{}", idx + 1),
                            badge_r,
                            TextStyle::Micro,
                            dim,
                            TextAlign::Center,
                            true,
                        );

                        let title = if p.version.is_empty() {
                            p.name.clone()
                        } else {
                            format!("{}  v{}", p.name, p.version)
                        };
                        self.renderer.draw_text(
                            &title,
                            rect(rr.left + 44.0, rr.top + 8.0, cw - 186.0, 20.0),
                            TextStyle::BodyMedium,
                            if p.enabled { fg } else { dim },
                            TextAlign::Left,
                            true,
                        );
                        if !p.description.is_empty() {
                            self.renderer.draw_text(
                                &p.description,
                                rect(rr.left + 44.0, rr.top + 28.0, cw - 186.0, 20.0),
                                TextStyle::Caption,
                                dim,
                                TextAlign::Left,
                                true,
                            );
                        }

                        // Up / Down reorder buttons
                        let up_r = rect(rr.right - 134.0, rr.top + 15.0, 28.0, 26.0);
                        let dn_r = rect(rr.right - 100.0, rr.top + 15.0, 28.0, 26.0);
                        let can_up = idx > 0;
                        let can_dn = idx + 1 < p_len;
                        self.draw_order_btn(up_r, "↑", can_up, &palette);
                        self.draw_order_btn(dn_r, "↓", can_dn, &palette);
                        if can_up {
                            self.hits.push(HitItem {
                                rect: up_r,
                                action: SettingAction::MovePlugin(p.id.clone(), -1),
                                in_content: true,
                            });
                        }
                        if can_dn {
                            self.hits.push(HitItem {
                                rect: dn_r,
                                action: SettingAction::MovePlugin(p.id.clone(), 1),
                                in_content: true,
                            });
                        }

                        let sw_r = rect(rr.right - 54.0, rr.top + 17.0, 40.0, 22.0);
                        self.draw_switch(sw_r, p.enabled, true, &palette);
                        self.hits.push(HitItem {
                            rect: sw_r,
                            action: SettingAction::TogglePlugin(p.id),
                            in_content: true,
                        });

                        if show_devices {
                            let div_y = rr.top + 56.0;
                            self.renderer.draw_line(
                                rr.left + 14.0,
                                div_y,
                                rr.right - 14.0,
                                div_y,
                                1.0,
                                border,
                            );
                            let sx = rr.left + 14.0;
                            let sw = cw - 28.0;
                            let mut sy = div_y + 6.0;
                            self.draw_sub_toggle_row(
                                sx,
                                sy,
                                sw,
                                i18n.t("lbl_peripheral_mouse"),
                                self.cfg.peripherals_mouse,
                                SettingAction::TogglePeripheralMouse,
                                &palette,
                            );
                            sy += 34.0;
                            self.draw_sub_toggle_row(
                                sx,
                                sy,
                                sw,
                                i18n.t("lbl_peripheral_headset"),
                                self.cfg.peripherals_headset,
                                SettingAction::TogglePeripheralHeadset,
                                &palette,
                            );
                            sy += 34.0;
                            self.draw_sub_toggle_row(
                                sx,
                                sy,
                                sw,
                                i18n.t("lbl_peripheral_keyboard"),
                                self.cfg.peripherals_keyboard,
                                SettingAction::TogglePeripheralKeyboard,
                                &palette,
                            );
                        }

                        y += card_h + 10.0;
                    }
                }
            }

            SettingsCategory::About => {
                // Fluent Multi-row About Card with green status pill (like reference Permissions card)
                let card = rect(cx, y, cw, 266.0);
                self.renderer.fill_rounded_rect(card, 7.0, surf);
                self.renderer.stroke_rounded_rect(card, 7.0, 1.0, border);

                icons::draw_info_icon(&self.renderer, cx + 22.0, y + 30.0, 16.0, dim);
                self.renderer.draw_text(
                    i18n.t("app_name"),
                    rect(cx + 44.0, y + 12.0, cw - 190.0, 20.0),
                    TextStyle::BodyMedium,
                    fg,
                    TextAlign::Left,
                    true,
                );
                self.renderer.draw_text(
                    "Rust · Direct2D · DirectComposition · WinRT",
                    rect(cx + 44.0, y + 32.0, cw - 190.0, 16.0),
                    TextStyle::Caption,
                    dim,
                    TextAlign::Left,
                    true,
                );

                // Fluent status pill: • Aktif · vX.Y.Z
                let ver_tag = format!("v{APP_VERSION}");
                let pill_r = rect(card.right - 122.0, y + 18.0, 106.0, 24.0);
                self.renderer.fill_rounded_rect(
                    pill_r,
                    12.0,
                    palette.success.with_alpha(0.14),
                );
                self.renderer
                    .fill_circle(pill_r.left + 13.0, pill_r.top + 12.0, 3.2, palette.success);
                self.renderer.draw_text(
                    &format!("Aktif · {ver_tag}"),
                    rect(pill_r.left + 20.0, pill_r.top, pill_r.right - pill_r.left - 24.0, 24.0),
                    TextStyle::Micro,
                    palette.success,
                    TextAlign::Left,
                    true,
                );

                self.renderer
                    .draw_line(card.left, y + 60.0, card.right, y + 60.0, 1.0, border);

                let rows = [
                    (i18n.t("about_version"), ver_tag.as_str()),
                    (i18n.t("about_developer"), "Efe Temel"),
                    (i18n.t("about_github"), "github.com/efetemel/dynamicisland"),
                ];
                for (idx, (k, v)) in rows.iter().enumerate() {
                    let ry = y + 70.0 + idx as f32 * 32.0;
                    self.renderer.draw_text(
                        k,
                        rect(cx + 18.0, ry, 140.0, 24.0),
                        TextStyle::Body,
                        dim,
                        TextAlign::Left,
                        true,
                    );
                    let val_col = if v.starts_with("github.com") { accent } else { fg };
                    self.renderer.draw_text(
                        v,
                        rect(cx + 168.0, ry, cw - 188.0, 24.0),
                        TextStyle::BodyMedium,
                        val_col,
                        TextAlign::Left,
                        true,
                    );
                }

                self.renderer.draw_line(
                    card.left,
                    y + 174.0,
                    card.right,
                    y + 174.0,
                    1.0,
                    border,
                );
                self.renderer.draw_text(
                    i18n.t("about_batterytray_note"),
                    rect(cx + 18.0, y + 184.0, cw - 36.0, 30.0),
                    TextStyle::CaptionWrap,
                    dim,
                    TextAlign::Left,
                    true,
                );

                self.renderer.draw_line(
                    card.left,
                    y + 220.0,
                    card.right,
                    y + 220.0,
                    1.0,
                    border,
                );
                let gh_btn = rect(card.right - 168.0, y + 228.0, 152.0, 28.0);
                self.draw_button(gh_btn, i18n.t("about_open_github"), false, false, &palette);
                self.hits.push(HitItem {
                    rect: gh_btn,
                    action: SettingAction::OpenGithub,
                    in_content: true,
                });
                y += 280.0;

                // ── WinUI 3 Updates Section ──
                y = self.draw_section_header(cx, y, i18n.t("upd_section"), dim);
                y = self.draw_toggle_row(
                    cx,
                    y,
                    cw,
                    i18n.t("upd_auto_check"),
                    Some(i18n.t("upd_auto_check_hint")),
                    self.cfg.auto_check_updates,
                    SettingAction::ToggleAutoCheckUpdates,
                    &palette,
                );

                let upd = self.updater.snapshot();
                let ucard_h = match &upd {
                    UpdateState::Available(_) => 106.0,
                    UpdateState::Downloading { .. } => 84.0,
                    _ => 64.0,
                };
                let ucard = rect(cx, y, cw, ucard_h);
                self.renderer.fill_rounded_rect(ucard, 4.0, surf);
                self.renderer.stroke_rounded_rect(ucard, 4.0, 1.0, border);

                match upd {
                    UpdateState::Idle => {
                        self.renderer.draw_text(
                            &format!("v{APP_VERSION} · github.com/efetemel/dynamicisland"),
                            rect(ucard.left + 16.0, ucard.top, cw - 200.0, ucard_h),
                            TextStyle::Body,
                            dim,
                            TextAlign::Left,
                            true,
                        );
                        let btn = rect(ucard.right - 178.0, ucard.top + 16.0, 162.0, 32.0);
                        self.draw_button(btn, i18n.t("upd_check_now"), true, false, &palette);
                        self.hits.push(HitItem {
                            rect: btn,
                            action: SettingAction::CheckUpdatesNow,
                            in_content: true,
                        });
                    }
                    UpdateState::Checking => {
                        self.renderer.draw_text(
                            i18n.t("upd_checking"),
                            rect(ucard.left + 16.0, ucard.top, cw - 32.0, ucard_h),
                            TextStyle::BodyMedium,
                            accent,
                            TextAlign::Left,
                            true,
                        );
                    }
                    UpdateState::UpToDate { checked_at } => {
                        self.renderer.fill_circle(
                            ucard.left + 22.0,
                            ucard.top + ucard_h * 0.5,
                            4.0,
                            palette.success,
                        );
                        self.renderer.draw_text(
                            &format!("{} (v{APP_VERSION}) · {}", i18n.t("upd_up_to_date"), checked_at),
                            rect(ucard.left + 34.0, ucard.top, cw - 210.0, ucard_h),
                            TextStyle::BodyMedium,
                            fg,
                            TextAlign::Left,
                            true,
                        );
                        let btn = rect(ucard.right - 156.0, ucard.top + 16.0, 140.0, 32.0);
                        self.draw_button(btn, i18n.t("upd_recheck"), false, false, &palette);
                        self.hits.push(HitItem {
                            rect: btn,
                            action: SettingAction::CheckUpdatesNow,
                            in_content: true,
                        });
                    }
                    UpdateState::Available(info) => {
                        self.renderer.fill_circle(ucard.left + 22.0, ucard.top + 22.0, 4.0, accent);
                        self.renderer.draw_text(
                            &format!("{}: {}", i18n.t("upd_available"), info.tag),
                            rect(ucard.left + 34.0, ucard.top + 10.0, cw - 50.0, 22.0),
                            TextStyle::BodyMedium,
                            fg,
                            TextAlign::Left,
                            true,
                        );
                        if !info.notes_preview.is_empty() {
                            self.renderer.draw_text(
                                &info.notes_preview,
                                rect(ucard.left + 16.0, ucard.top + 34.0, cw - 32.0, 22.0),
                                TextStyle::Caption,
                                dim,
                                TextAlign::Left,
                                true,
                            );
                        }
                        let mut bx = ucard.right - 16.0;
                        let gh_r = rect(bx - 124.0, ucard.bottom - 40.0, 124.0, 30.0);
                        self.draw_button(gh_r, i18n.t("upd_open_release"), false, false, &palette);
                        self.hits.push(HitItem {
                            rect: gh_r,
                            action: SettingAction::OpenUpdateRelease(info.html_url.clone()),
                            in_content: true,
                        });
                        bx = gh_r.left - 8.0;
                        if info.exe_download_url.is_some() {
                            let dl_r = rect(bx - 154.0, ucard.bottom - 40.0, 154.0, 30.0);
                            self.draw_button(
                                dl_r,
                                i18n.t("upd_download_install"),
                                true,
                                false,
                                &palette,
                            );
                            self.hits.push(HitItem {
                                rect: dl_r,
                                action: SettingAction::DownloadAndInstallUpdate,
                                in_content: true,
                            });
                        }
                    }
                    UpdateState::Downloading {
                        progress,
                        downloaded_kb,
                        total_kb,
                    } => {
                        let pct = (progress * 100.0).round() as u32;
                        let label = if total_kb > 0 {
                            format!(
                                "{}… %{} ({:.1} / {:.1} MB)",
                                i18n.t("upd_downloading"),
                                pct,
                                downloaded_kb as f32 / 1024.0,
                                total_kb as f32 / 1024.0
                            )
                        } else {
                            format!("{}… %{}", i18n.t("upd_downloading"), pct)
                        };
                        self.renderer.draw_text(
                            &label,
                            rect(ucard.left + 16.0, ucard.top + 14.0, cw - 32.0, 22.0),
                            TextStyle::BodyMedium,
                            fg,
                            TextAlign::Left,
                            true,
                        );
                        let bar_r = rect(ucard.left + 16.0, ucard.bottom - 26.0, cw - 32.0, 6.0);
                        self.renderer.fill_rounded_rect(bar_r, 3.0, bg);
                        if progress > 0.01 {
                            self.renderer.fill_rounded_rect(
                                rect(bar_r.left, bar_r.top, (cw - 32.0) * progress.clamp(0.0, 1.0), 6.0),
                                3.0,
                                accent,
                            );
                        }
                    }
                    UpdateState::ReadyToRestart { .. } => {
                        self.renderer.draw_text(
                            i18n.t("upd_restarting"),
                            rect(ucard.left + 16.0, ucard.top, cw - 32.0, ucard_h),
                            TextStyle::BodyMedium,
                            palette.success,
                            TextAlign::Left,
                            true,
                        );
                    }
                    UpdateState::Error(msg) => {
                        self.renderer.draw_text(
                            &msg,
                            rect(ucard.left + 16.0, ucard.top, cw - 170.0, ucard_h),
                            TextStyle::CaptionWrap,
                            palette.danger,
                            TextAlign::Left,
                            true,
                        );
                        let btn = rect(ucard.right - 140.0, ucard.top + 16.0, 124.0, 32.0);
                        self.draw_button(btn, i18n.t("media_lyrics_retry"), false, false, &palette);
                        self.hits.push(HitItem {
                            rect: btn,
                            action: SettingAction::CheckUpdatesNow,
                            in_content: true,
                        });
                    }
                }
                y += ucard_h + 12.0;
            }
        }

        self.content_height = (y - start_y) + 24.0;
        self.renderer.pop_rect_clip();

        // Thin scrollbar when content overflows
        let max_s = self.max_scroll();
        if max_s > 1.0 {
            let track_h = (clip_r.bottom - clip_r.top - 12.0).max(20.0);
            let viewport_h = clip_r.bottom - clip_r.top;
            let thumb_h = ((viewport_h / self.content_height) * track_h).clamp(28.0, track_h);
            let frac = (self.scroll_y / max_s).clamp(0.0, 1.0);
            let thumb_y = clip_r.top + 6.0 + frac * (track_h - thumb_h);
            self.renderer.fill_rounded_rect(
                rect(self.width - 9.0, thumb_y, 4.0, thumb_h),
                2.0,
                dim.with_alpha(0.35),
            );
        }

        // Footer bar
        let foot_y = self.height - footer_h;
        self.renderer
            .draw_line(side_w, foot_y, self.width, foot_y, 1.0, border);
        self.renderer.draw_text(
            i18n.t("lbl_save_note"),
            rect(cx, foot_y, cw, footer_h),
            TextStyle::Micro,
            dim,
            TextAlign::Left,
            true,
        );

        if self.renderer.end_draw_immediate() {
            // Recover cleanly from D2DERR_RECREATE_TARGET / DXGI_ERROR_DEVICE_REMOVED
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(self.hwnd, &mut rc);
            }
            let cw = (rc.right - rc.left).max(1) as u32;
            let ch = (rc.bottom - rc.top).max(1) as u32;
            if let Ok(new_r) = D2DRenderer::new(self.hwnd, cw, ch, self.dpi_scale) {
                self.renderer = new_r;
                self.sv_bmp = None;
                self.hue_bmp = None;
            }
        }
    }

    fn draw_section_header(&self, x: f32, y: f32, text: &str, _color: Color) -> f32 {
        let (p, _, _) = self.fluent_palette();
        self.renderer.draw_text(
            text,
            rect(x, y, 420.0, 20.0),
            TextStyle::BodyMedium,
            p.text_primary,
            TextAlign::Left,
            true,
        );
        y + 30.0
    }

    fn draw_live_preview(&self, x: f32, y: f32, w: f32, p: &ThemePalette, i18n: &I18n) {
        let stage = rect(x, y, w, 74.0);
        let stage_bg = if self.cfg.color_mode == ColorMode::Dark {
            Color::from_rgb(26, 29, 36)
        } else {
            Color::from_rgb(214, 219, 226)
        };
        self.renderer.fill_rounded_rect(stage, 12.0, stage_bg);
        self.renderer.stroke_rounded_rect(stage, 12.0, 1.0, p.border);

        // Proportional compact pill preview
        let pw = self.cfg.pill_width.min(w - 36.0);
        let ph = self.cfg.pill_height.min(54.0);
        let pr = self.cfg.pill_corner_radius.min(ph * 0.5);
        let px = x + (w - pw) * 0.5;
        let py = y + (74.0 - ph) * 0.5;
        let pill_r = rect(px, py, pw, ph);

        self.renderer.fill_rounded_rect(
            rect(px - 1.0, py + 2.0, pw + 2.0, ph + 2.0),
            pr + 1.0,
            Color::from_rgba(0, 0, 0, 0.24),
        );
        self.renderer.fill_rounded_rect(pill_r, pr, p.background);
        if self.cfg.border_width > 0.05 {
            self.renderer
                .stroke_rounded_rect(pill_r, pr, self.cfg.border_width, p.border);
        }

        let cy = py + ph * 0.5;
        self.renderer.fill_circle(px + 15.0, cy, 3.5, p.accent);
        let greet = format!("{} {}", i18n.t("greeting_default"), self.cfg.user_name.trim());
        self.renderer.draw_text(
            &greet,
            rect(px + 26.0, py, (pw - 86.0).max(40.0), ph),
            TextStyle::Caption,
            p.text_primary,
            TextAlign::Left,
            true,
        );
        self.renderer.draw_text(
            "15:17",
            rect(pill_r.right - 54.0, py, 42.0, ph),
            TextStyle::Micro,
            p.text_secondary,
            TextAlign::Right,
            true,
        );
    }

    fn draw_label(&self, x: f32, y: f32, text: &str, color: Color) {
        self.renderer.draw_text(
            text,
            rect(x, y, 172.0, 30.0),
            TextStyle::Body,
            color,
            TextAlign::Left,
            true,
        );
    }

    fn draw_button(&self, r: D2D_RECT_F, label: &str, active: bool, danger: bool, p: &ThemePalette) {
        let hovered = is_hov_in_clip(self.hover_pos, r, self.content_clip);
        let bg = if danger {
            p.danger
        } else if hovered {
            p.surface_hover
        } else {
            p.surface
        };
        let fg = if danger {
            Color::from_rgb(255, 255, 255)
        } else {
            p.text_primary
        };
        let btn_border = if active && !danger { p.accent } else { p.border };
        self.renderer.fill_rounded_rect(r, 4.0, bg);
        if !danger {
            self.renderer
                .stroke_rounded_rect(r, 4.0, if active { 1.3 } else { 1.0 }, btn_border);
            // WinUI 3 ControlElevationBorder subtle top highlight
            if !active && self.cfg.color_mode == ColorMode::Dark {
                self.renderer.draw_line(
                    r.left + 4.0,
                    r.top + 0.6,
                    r.right - 4.0,
                    r.top + 0.6,
                    1.0,
                    Color::from_rgba(255, 255, 255, 0.09),
                );
            }
        }
        self.renderer
            .draw_text(label, r, TextStyle::Caption, fg, TextAlign::Center, true);
    }

    fn draw_action_card_row(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        btn_label: &str,
        danger: bool,
        action: SettingAction,
        p: &ThemePalette,
    ) -> f32 {
        let card_h = 56.0;
        let card = rect(x, y, w, card_h);
        self.renderer.fill_rounded_rect(card, 4.0, p.surface);
        self.renderer.stroke_rounded_rect(card, 4.0, 1.0, p.border);
        self.renderer.draw_text(
            label,
            rect(x + 16.0, card.top, w - 210.0, card_h),
            TextStyle::Body,
            p.text_primary,
            TextAlign::Left,
            true,
        );
        let bw = (btn_label.chars().count() as f32 * 7.2 + 28.0).clamp(110.0, 210.0);
        let br = rect(card.right - 16.0 - bw, card.top + 10.0, bw, 32.0);
        self.draw_button(br, btn_label, danger, danger, p);
        self.hits.push(HitItem {
            rect: br,
            action,
            in_content: true,
        });
        y + card_h + 4.0
    }

    fn draw_order_btn(&self, r: D2D_RECT_F, label: &str, enabled: bool, p: &ThemePalette) {
        let hovered = enabled && is_hov_in_clip(self.hover_pos, r, self.content_clip);
        let bg = if hovered {
            p.surface_hover
        } else {
            p.surface
        };
        let fg = if enabled {
            p.text_primary
        } else {
            p.text_secondary.with_alpha(p.text_secondary.a * 0.45)
        };
        self.renderer.fill_rounded_rect(r, 4.0, bg);
        self.renderer.stroke_rounded_rect(
            r,
            4.0,
            1.0,
            if enabled {
                p.border
            } else {
                p.border.with_alpha(p.border.a * 0.45)
            },
        );
        self.renderer
            .draw_text(label, r, TextStyle::BodyMedium, fg, TextAlign::Center, true);
    }

    fn draw_switch(&self, r: D2D_RECT_F, on: bool, enabled: bool, p: &ThemePalette) {
        let alpha = if enabled { 1.0 } else { 0.45 };
        let radius = (r.bottom - r.top) * 0.5;
        if on {
            self.renderer
                .fill_rounded_rect(r, radius, p.accent.with_alpha(alpha));
        } else {
            // Exact WinUI 3 Off switch: hollow track with crisp muted outline
            let outline = if self.cfg.color_mode == ColorMode::Dark {
                Color::from_rgb(142, 142, 142).with_alpha(alpha)
            } else {
                Color::from_rgb(118, 118, 118).with_alpha(alpha)
            };
            self.renderer
                .fill_rounded_rect(r, radius, p.background.with_alpha(0.35 * alpha));
            self.renderer.stroke_rounded_rect(r, radius, 1.2, outline);
        }
        let thumb_r = radius - 3.6;
        let thumb_x = if on {
            r.right - radius
        } else {
            r.left + radius
        };
        let thumb_col = if on {
            p.accent_text.with_alpha(alpha)
        } else if self.cfg.color_mode == ColorMode::Dark {
            Color::from_rgb(208, 208, 208).with_alpha(alpha)
        } else {
            Color::from_rgb(96, 96, 96).with_alpha(alpha)
        };
        self.renderer
            .fill_circle(thumb_x, r.top + radius, thumb_r, thumb_col);
    }

    fn draw_segmented_row<T: Copy + PartialEq>(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        options: &[(&str, T)],
        current: T,
        make_action: impl Fn(T) -> SettingAction,
        p: &ThemePalette,
    ) -> f32 {
        let card_h = 56.0;
        let card = rect(x, y, w, card_h);
        self.renderer.fill_rounded_rect(card, 4.0, p.surface);
        self.renderer.stroke_rounded_rect(card, 4.0, 1.0, p.border);

        let seg_w = (match options.len() {
            1..=2 => 204.0_f32,
            3 => 296.0_f32,
            _ => 320.0_f32,
        })
        .min((w - 190.0).max(160.0));
        let seg_x = card.right - 16.0 - seg_w;

        self.renderer.draw_text(
            label,
            rect(x + 16.0, card.top, (seg_x - x - 26.0).max(80.0), card_h),
            TextStyle::Body,
            p.text_primary,
            TextAlign::Left,
            true,
        );

        let container = rect(seg_x, card.top + 12.0, seg_w, 32.0);
        self.renderer
            .fill_rounded_rect(container, 5.0, p.background);
        self.renderer
            .stroke_rounded_rect(container, 5.0, 1.0, p.border);

        let n = options.len().max(1) as f32;
        let pad = 3.0;
        let item_w = (seg_w - pad * 2.0) / n;
        for (i, (lbl, val)) in options.iter().enumerate() {
            let ir = rect(
                seg_x + pad + i as f32 * item_w,
                container.top + pad,
                item_w,
                32.0 - pad * 2.0,
            );
            let active = *val == current;
            let hovered = is_hov_in_clip(self.hover_pos, ir, self.content_clip);
            if active {
                self.renderer.fill_rounded_rect(ir, 4.0, p.surface_hover);
                self.renderer.stroke_rounded_rect(ir, 4.0, 1.0, p.border);
                // WinUI 3 SelectorBar indicator: crisp centered 16x2.5px pill inside the active segment
                let pill_w = 16.0_f32.min((item_w - 16.0).max(8.0));
                let pill_x = ir.left + (item_w - pill_w) * 0.5;
                self.renderer.fill_rounded_rect(
                    rect(pill_x, ir.bottom - 2.5, pill_w, 2.5),
                    1.25,
                    p.accent,
                );
            } else if hovered {
                self.renderer.fill_rounded_rect(
                    ir,
                    4.0,
                    p.surface_hover.with_alpha(p.surface_hover.a * 0.65),
                );
            }
            self.renderer.draw_text(
                lbl,
                rect(ir.left, ir.top - 1.0, item_w, ir.bottom - ir.top),
                if active { TextStyle::BodyMedium } else { TextStyle::Caption },
                if active || hovered {
                    p.text_primary
                } else {
                    p.text_secondary
                },
                TextAlign::Center,
                true,
            );
            self.hits.push(HitItem {
                rect: ir,
                action: make_action(*val),
                in_content: true,
            });
        }
        y + card_h + 4.0
    }

    fn draw_toggle_row(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        hint: Option<&str>,
        value: bool,
        action: SettingAction,
        p: &ThemePalette,
    ) -> f32 {
        let card_h = if hint.is_some() { 64.0 } else { 56.0 };
        let card = rect(x, y, w, card_h);
        let hovered = is_hov_in_clip(self.hover_pos, card, self.content_clip);
        self.renderer.fill_rounded_rect(
            card,
            4.0,
            if hovered {
                p.surface_hover
            } else {
                p.surface
            },
        );
        self.renderer.stroke_rounded_rect(card, 4.0, 1.0, p.border);

        if let Some(sub) = hint {
            self.renderer.draw_text(
                label,
                rect(x + 16.0, card.top + 11.0, w - 130.0, 20.0),
                TextStyle::BodyMedium,
                p.text_primary,
                TextAlign::Left,
                true,
            );
            self.renderer.draw_text(
                sub,
                rect(x + 16.0, card.top + 32.0, w - 130.0, 16.0),
                TextStyle::Caption,
                p.text_secondary,
                TextAlign::Left,
                true,
            );
        } else {
            self.renderer.draw_text(
                label,
                rect(x + 16.0, card.top, w - 130.0, card_h),
                TextStyle::Body,
                p.text_primary,
                TextAlign::Left,
                true,
            );
        }

        let state_txt = if self.cfg.language == "en" {
            if value { "On" } else { "Off" }
        } else if value {
            "Açık"
        } else {
            "Kapalı"
        };
        let sw_h = 20.0;
        let sw_y = card.top + (card_h - sw_h) * 0.5;
        let tr = rect(card.right - 54.0, sw_y, 38.0, sw_h);
        self.renderer.draw_text(
            state_txt,
            rect(tr.left - 50.0, card.top, 42.0, card_h),
            TextStyle::Caption,
            if value { p.text_primary } else { p.text_secondary },
            TextAlign::Right,
            true,
        );
        self.draw_switch(tr, value, true, p);
        self.hits.push(HitItem {
            rect: card,
            action,
            in_content: true,
        });
        y + card_h + 4.0
    }

    fn draw_sub_toggle_row(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        value: bool,
        action: SettingAction,
        p: &ThemePalette,
    ) {
        self.renderer.draw_text(
            label,
            rect(x, y, w - 96.0, 28.0),
            TextStyle::Body,
            p.text_primary,
            TextAlign::Left,
            true,
        );
        let state_txt = if self.cfg.language == "en" {
            if value { "On" } else { "Off" }
        } else if value {
            "Açık"
        } else {
            "Kapalı"
        };
        let tr = rect(x + w - 40.0, y + 4.0, 38.0, 20.0);
        self.renderer.draw_text(
            state_txt,
            rect(tr.left - 48.0, y, 42.0, 28.0),
            TextStyle::Caption,
            if value { p.text_primary } else { p.text_secondary },
            TextAlign::Right,
            true,
        );
        self.draw_switch(tr, value, true, p);
        self.hits.push(HitItem {
            rect: rect(x + w - 92.0, y, 92.0, 28.0),
            action,
            in_content: true,
        });
    }

    fn draw_slider_row(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        value_txt: &str,
        norm: f32,
        kind: SliderKind,
        p: &ThemePalette,
    ) -> f32 {
        let norm = norm.clamp(0.0, 1.0);
        let card_h = 56.0;
        let card = rect(x, y, w, card_h);
        self.renderer.fill_rounded_rect(card, 4.0, p.surface);
        self.renderer.stroke_rounded_rect(card, 4.0, 1.0, p.border);

        let val_w = 58.0;
        let track_w = 220.0_f32.min((w - 280.0).max(120.0));
        let track_left = card.right - 16.0 - val_w - 12.0 - track_w;
        let cy = card.top + card_h * 0.5;

        self.renderer.draw_text(
            label,
            rect(x + 16.0, card.top, (track_left - x - 26.0).max(90.0), card_h),
            TextStyle::Body,
            p.text_primary,
            TextAlign::Left,
            true,
        );

        self.renderer
            .fill_rounded_rect(rect(track_left, cy - 2.0, track_w, 4.0), 2.0, p.surface_hover);
        let fill_w = (track_w * norm).max(4.0);
        self.renderer
            .fill_rounded_rect(rect(track_left, cy - 2.0, fill_w, 4.0), 2.0, p.accent);

        let thumb_x = track_left + track_w * norm;
        let is_dragging = self
            .active_drag
            .as_ref()
            .map(|d| matches!(d, ActiveDrag::Slider { kind: k, .. } if *k == kind))
            .unwrap_or(false);
        let hit_r = rect(track_left - 8.0, card.top + 8.0, track_w + 16.0, 36.0);
        let hovered = is_dragging || is_hov_in_clip(self.hover_pos, hit_r, self.content_clip);
        let outer_r = if hovered { 8.0 } else { 7.0 };
        let inner_r = if hovered { 4.8 } else { 4.0 };
        self.renderer.fill_circle(thumb_x, cy, outer_r, p.surface_hover);
        self.renderer.stroke_circle(thumb_x, cy, outer_r, 1.0, p.border);
        self.renderer.fill_circle(thumb_x, cy, inner_r, p.accent);

        self.renderer.draw_text(
            value_txt,
            rect(card.right - val_w - 16.0, card.top, val_w, card_h),
            TextStyle::Caption,
            p.text_secondary,
            TextAlign::Right,
            true,
        );

        self.hits.push(HitItem {
            rect: hit_r,
            action: SettingAction::Slider {
                kind,
                track_left,
                track_w,
            },
            in_content: true,
        });
        y + card_h + 4.0
    }

    fn draw_text_box(
        &self,
        ir: D2D_RECT_F,
        value: &str,
        focused: bool,
        swatch: Option<Color>,
        p: &ThemePalette,
    ) {
        self.renderer.fill_rounded_rect(
            ir,
            4.0,
            if focused {
                p.background
            } else {
                p.surface_hover
            },
        );
        self.renderer.stroke_rounded_rect(ir, 4.0, 1.0, p.border);
        // Official WinUI 3 TextBox signature: 2px bottom accent bar on focus
        if focused {
            self.renderer.fill_rounded_rect(
                rect(ir.left + 1.0, ir.bottom - 2.0, (ir.right - ir.left - 2.0).max(4.0), 2.0),
                1.0,
                p.accent,
            );
        } else {
            self.renderer.draw_line(
                ir.left + 3.0,
                ir.bottom - 0.5,
                ir.right - 3.0,
                ir.bottom - 0.5,
                1.0,
                if self.cfg.color_mode == ColorMode::Dark {
                    Color::from_rgba(255, 255, 255, 0.35)
                } else {
                    Color::from_rgba(0, 0, 0, 0.32)
                },
            );
        }
        let mut text_left = ir.left + 10.0;
        if let Some(col) = swatch {
            let sr = rect(ir.left + 7.0, ir.top + 7.0, 18.0, 18.0);
            self.renderer.fill_rounded_rect(sr, 4.0, col);
            self.renderer.stroke_rounded_rect(sr, 4.0, 1.0, p.border);
            text_left = sr.right + 8.0;
        }
        let display = if focused {
            format!("{value}|")
        } else {
            value.to_string()
        };
        let h = ir.bottom - ir.top;
        self.renderer.draw_text(
            &display,
            rect(text_left, ir.top, (ir.right - text_left - 10.0).max(20.0), h),
            TextStyle::Body,
            p.text_primary,
            TextAlign::Left,
            true,
        );
    }

    fn draw_text_input_row(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        value: &str,
        focused: bool,
        field: TextFieldFocus,
        swatch: Option<Color>,
        p: &ThemePalette,
    ) -> f32 {
        let card_h = 56.0;
        let card = rect(x, y, w, card_h);
        self.renderer.fill_rounded_rect(card, 4.0, p.surface);
        self.renderer.stroke_rounded_rect(card, 4.0, 1.0, p.border);

        let inp_w = 240.0_f32.min((w - 200.0).max(140.0));
        let ir = rect(card.right - 16.0 - inp_w, card.top + 10.0, inp_w, 32.0);
        self.renderer.draw_text(
            label,
            rect(x + 16.0, card.top, (ir.left - x - 26.0).max(80.0), card_h),
            TextStyle::Body,
            p.text_primary,
            TextAlign::Left,
            true,
        );
        self.draw_text_box(ir, value, focused, swatch, p);
        self.hits.push(HitItem {
            rect: ir,
            action: SettingAction::FocusField(field),
            in_content: true,
        });
        y + card_h + 4.0
    }

    fn apply_slider(&mut self, kind: SliderKind, track_left: f32, track_w: f32, mouse_x: f32) {
        let t = ((mouse_x - track_left) / track_w.max(1.0)).clamp(0.0, 1.0);
        match kind {
            SliderKind::Opacity => {
                self.cfg.opacity = ((0.60 + t * 0.40) * 100.0).round() / 100.0;
            }
            SliderKind::PillRadius => {
                self.cfg.pill_corner_radius = (4.0 + t * 24.0).round();
            }
            SliderKind::PanelRadius => {
                self.cfg.panel_corner_radius = (6.0 + t * 34.0).round();
            }
            SliderKind::BorderWidth => {
                self.cfg.border_width = (t * 3.0 * 2.0).round() / 2.0;
            }
            SliderKind::PillWidth => {
                self.cfg.pill_width = ((180.0 + t * 240.0) / 4.0).round() * 4.0;
            }
            SliderKind::PillHeight => {
                self.cfg.pill_height = ((28.0 + t * 28.0) / 2.0).round() * 2.0;
            }
            SliderKind::PanelWidth => {
                self.cfg.panel_width = ((440.0 + t * 180.0) / 4.0).round() * 4.0;
            }
            SliderKind::PanelHeight => {
                self.cfg.panel_height = ((240.0 + t * 100.0) / 4.0).round() * 4.0;
            }
            SliderKind::AnimSpeed => {
                self.cfg.animation_speed = ((0.45 + t * 1.75) * 20.0).round() / 20.0;
            }
            SliderKind::TopOffset => {
                self.cfg.top_offset = (t * 60.0).round();
            }
            SliderKind::HorizontalOffset => {
                self.cfg.horizontal_offset = (((-240.0 + t * 480.0) / 4.0).round()) * 4.0;
            }
            SliderKind::HoverTriggerWidth => {
                self.cfg.hover_trigger_width = ((120.0 + t * 440.0) / 10.0).round() * 10.0;
            }
            SliderKind::HoverOpenDelay => {
                self.cfg.hover_open_delay_ms = ((t * 500.0 / 10.0).round() * 10.0) as u32;
            }
            SliderKind::HoverCloseDelay => {
                self.cfg.hover_close_delay_ms = (((100.0 + t * 1100.0) / 20.0).round() * 20.0) as u32;
            }
            SliderKind::NotifPeekDuration => {
                self.cfg.notif_peek_duration_secs = (2.0 + t * 10.0).round() as u32;
            }
        }
    }

    fn handle_click(&mut self, x: f32, y: f32) {
        let mut clicked = None;
        for h in &self.hits {
            if h.in_content && !point_in_rect(x, y, self.content_clip) {
                continue;
            }
            if point_in_rect(x, y, h.rect) {
                clicked = Some(h.action.clone());
                break;
            }
        }

        let Some(action) = clicked else {
            self.focus = TextFieldFocus::None;
            self.reset_armed = false;
            self.city_dropdown_open = false;
            self.render();
            return;
        };

        if !matches!(action, SettingAction::ResetDefaults) {
            self.reset_armed = false;
        }

        let mut reload_plugins = false;
        let mut weather_changed = false;

        match action {
            SettingAction::SelectCategory(cat) => {
                if self.category != cat {
                    self.category = cat;
                    self.scroll_y = 0.0;
                    self.city_dropdown_open = false;
                }
                self.focus = TextFieldFocus::None;
            }
            SettingAction::FocusField(f) => {
                self.focus = f;
            }
            SettingAction::SetGreetingMode(m) => {
                self.cfg.greeting_mode = m;
                if m != GreetingMode::CustomOnly && self.focus == TextFieldFocus::CustomGreeting {
                    self.focus = TextFieldFocus::None;
                }
            }
            SettingAction::SetLanguage(lang) => {
                self.cfg.language = lang;
                self.i18n = I18n::load(&self.cfg.language);
                let title = HSTRING::from(self.i18n.t("settings_title"));
                unsafe {
                    let _ = SetWindowTextW(self.hwnd, &title);
                }
            }
            SettingAction::ToggleAutostart => {
                self.cfg.autostart = !self.cfg.autostart;
                self.cfg.apply_autostart();
            }
            SettingAction::OpenConfigFile => {
                let path = AppConfig::config_path();
                let _ = self.cfg.save();
                shell_open(&path.to_string_lossy());
                return;
            }
            SettingAction::ResetDefaults => {
                if !self.reset_armed {
                    self.reset_armed = true;
                    self.render();
                    return;
                }
                self.reset_armed = false;
                self.cfg = AppConfig::default();
                self.cfg.apply_autostart();
                self.i18n = I18n::load(&self.cfg.language);
                let title = HSTRING::from(self.i18n.t("settings_title"));
                unsafe {
                    let _ = SetWindowTextW(self.hwnd, &title);
                }
                self.accent_hex_buf.clear();
                self.color_picker_open = false;
                self.city_dropdown_open = false;
                let (h, s, v) = rgb_to_hsv(self.cfg.palette().accent);
                self.picker_h = h;
                self.picker_s = s;
                self.picker_v = v;
                for p in &mut self.plugins {
                    p.enabled = true;
                }
                self.mica_active = sync_titlebar_theme(self.hwnd, self.cfg.color_mode);
                reload_plugins = true;
                weather_changed = true;
            }
            SettingAction::SetTheme(t) => self.cfg.theme_preset = t,
            SettingAction::SetColorMode(m) => {
                self.cfg.color_mode = m;
                self.mica_active = sync_titlebar_theme(self.hwnd, m);
            }
            SettingAction::SetAccent(hex) => {
                self.accent_hex_buf = hex.clone().unwrap_or_default();
                self.cfg.custom_colors.accent = hex;
                if let Some(c) = self.cfg.custom_colors.accent.as_deref().and_then(Color::from_hex) {
                    let (h, s, v) = rgb_to_hsv(c);
                    self.picker_h = h;
                    self.picker_s = s;
                    self.picker_v = v;
                }
            }
            SettingAction::ToggleColorPicker => {
                self.color_picker_open = !self.color_picker_open;
                if self.color_picker_open {
                    let cur = self
                        .cfg
                        .custom_colors
                        .accent
                        .as_deref()
                        .and_then(Color::from_hex)
                        .unwrap_or_else(|| self.cfg.palette().accent);
                    let (h, s, v) = rgb_to_hsv(cur);
                    self.picker_h = h;
                    self.picker_s = s;
                    self.picker_v = v;
                }
                self.render();
                return;
            }
            SettingAction::ColorSvDrag { rect: r } => {
                self.focus = TextFieldFocus::None;
                self.apply_color_sv(r, x, y);
                self.active_drag = Some(ActiveDrag::ColorSv(r));
                unsafe {
                    let _ = SetCapture(self.hwnd);
                }
            }
            SettingAction::ColorHueDrag { rect: r } => {
                self.focus = TextFieldFocus::None;
                self.apply_color_hue(r, x);
                self.active_drag = Some(ActiveDrag::ColorHue(r));
                unsafe {
                    let _ = SetCapture(self.hwnd);
                }
            }
            SettingAction::Slider {
                kind,
                track_left,
                track_w,
            } => {
                self.focus = TextFieldFocus::None;
                self.apply_slider(kind, track_left, track_w, x);
                self.active_drag = Some(ActiveDrag::Slider {
                    kind,
                    track_left,
                    track_w,
                });
                unsafe {
                    let _ = SetCapture(self.hwnd);
                }
            }
            SettingAction::SetAnimProfile(p) => self.cfg.animation_profile = p,
            SettingAction::SetTabTransition(t) => self.cfg.tab_transition = t,
            SettingAction::ToggleSmoothMetrics => {
                self.cfg.smooth_metrics = !self.cfg.smooth_metrics;
            }
            SettingAction::SetDisplayMode(m) => self.cfg.display_mode = m,
            SettingAction::ToggleHideFullscreen => {
                self.cfg.hide_in_fullscreen = !self.cfg.hide_in_fullscreen;
            }
            SettingAction::ToggleHideMaximized => {
                self.cfg.hide_when_maximized = !self.cfg.hide_when_maximized;
            }
            SettingAction::ToggleShowSeconds => {
                self.cfg.show_seconds = !self.cfg.show_seconds;
            }
            SettingAction::ToggleSystemInPill => {
                self.cfg.show_system_in_pill = !self.cfg.show_system_in_pill;
            }
            SettingAction::ToggleMediaFilterSocial => {
                self.cfg.media_filter_social = !self.cfg.media_filter_social;
            }
            SettingAction::ToggleMediaIgnoreBrowsers => {
                self.cfg.media_ignore_browsers = !self.cfg.media_ignore_browsers;
            }
            SettingAction::ToggleSmartDefaultTab => {
                self.cfg.smart_default_tab = !self.cfg.smart_default_tab;
            }
            SettingAction::CycleMonitor => {
                self.cfg.monitor_index = (self.cfg.monitor_index + 1) % self.monitor_count.max(1);
            }
            SettingAction::ToggleModule(tab) => self.cfg.toggle_tab(tab),
            SettingAction::MoveModule(tab, d) => self.cfg.move_tab(tab, d),
            SettingAction::ResetTabOrder => self.cfg.reset_tab_order(),
            SettingAction::ToggleCityDropdown => {
                self.city_dropdown_open = !self.city_dropdown_open;
                if self.city_dropdown_open {
                    if let Some(pos) = CITY_PRESETS
                        .iter()
                        .position(|c| c.eq_ignore_ascii_case(&self.cfg.weather_city))
                    {
                        let max_off = CITY_PRESETS.len().saturating_sub(7);
                        self.city_dropdown_scroll = pos.saturating_sub(2).min(max_off);
                    }
                }
                self.render();
                self.clamp_scroll();
                return;
            }
            SettingAction::SelectWeatherCity(city) => {
                self.cfg.weather_city = city;
                self.city_dropdown_open = false;
                weather_changed = true;
            }
            SettingAction::SetTempUnit(u) => self.cfg.temp_unit = u,
            SettingAction::TogglePlugin(id) => {
                if let Some(pos) = self.cfg.disabled_plugins.iter().position(|x| x == &id) {
                    self.cfg.disabled_plugins.remove(pos);
                } else {
                    self.cfg.disabled_plugins.push(id.clone());
                }
                if id == "battery-devices" {
                    self.cfg.peripherals_enabled = !self.cfg.disabled_plugins.contains(&id);
                }
                for item in &mut self.plugins {
                    if item.id == id {
                        item.enabled = !self.cfg.disabled_plugins.contains(&id);
                    }
                }
                reload_plugins = true;
            }
            SettingAction::MovePlugin(id, delta) => {
                let ids: Vec<String> = self.plugins.iter().map(|p| p.id.clone()).collect();
                self.cfg.move_plugin(&id, delta, &ids);
                let order = self.cfg.plugin_order.clone();
                self.plugins.sort_by_key(|p| {
                    order
                        .iter()
                        .position(|oid| oid == &p.id)
                        .unwrap_or(usize::MAX)
                });
                reload_plugins = true;
            }
            SettingAction::TogglePeripheralsEnabled => {
                self.cfg.peripherals_enabled = !self.cfg.peripherals_enabled;
                if self.cfg.peripherals_enabled {
                    self.cfg
                        .disabled_plugins
                        .retain(|x| x != "battery-devices");
                } else if !self
                    .cfg
                    .disabled_plugins
                    .iter()
                    .any(|x| x == "battery-devices")
                {
                    self.cfg.disabled_plugins.push("battery-devices".to_string());
                }
                for item in &mut self.plugins {
                    if item.id == "battery-devices" {
                        item.enabled = self.cfg.peripherals_enabled;
                    }
                }
                reload_plugins = true;
            }
            SettingAction::TogglePeripheralMouse => {
                self.cfg.peripherals_mouse = !self.cfg.peripherals_mouse;
            }
            SettingAction::TogglePeripheralHeadset => {
                self.cfg.peripherals_headset = !self.cfg.peripherals_headset;
            }
            SettingAction::TogglePeripheralKeyboard => {
                self.cfg.peripherals_keyboard = !self.cfg.peripherals_keyboard;
            }
            SettingAction::ReloadPlugins => reload_plugins = true,
            SettingAction::OpenPluginsFolder => {
                let dir = PluginManager::primary_plugins_dir();
                let _ = std::process::Command::new("explorer").arg(dir).spawn();
                return;
            }
            SettingAction::OpenGithub => {
                shell_open("https://github.com/efetemel/dynamicisland");
                return;
            }
            SettingAction::ToggleAutoCheckUpdates => {
                self.cfg.auto_check_updates = !self.cfg.auto_check_updates;
            }
            SettingAction::CheckUpdatesNow => {
                self.updater.check_now(false);
                self.render();
                return;
            }
            SettingAction::DownloadAndInstallUpdate => {
                self.updater.download_and_install();
                self.render();
                return;
            }
            SettingAction::OpenUpdateRelease(url) => {
                shell_open(&url);
                return;
            }
        }

        let _ = self.cfg.save();
        self.emit(reload_plugins, weather_changed, false);
        self.render();
    }

    fn apply_color_sv(&mut self, r: D2D_RECT_F, mx: f32, my: f32) {
        self.picker_s = ((mx - r.left) / (r.right - r.left).max(1.0)).clamp(0.0, 1.0);
        self.picker_v = (1.0 - (my - r.top) / (r.bottom - r.top).max(1.0)).clamp(0.0, 1.0);
        self.commit_picker_color();
    }

    fn apply_color_hue(&mut self, r: D2D_RECT_F, mx: f32) {
        self.picker_h = (((mx - r.left) / (r.right - r.left).max(1.0)).clamp(0.0, 1.0)) * 359.5;
        self.commit_picker_color();
    }

    fn commit_picker_color(&mut self) {
        let (r, g, b) = hsv_to_rgb(self.picker_h, self.picker_s, self.picker_v);
        let hex = format!("#{:02X}{:02X}{:02X}", r, g, b);
        self.accent_hex_buf = hex.clone();
        self.cfg.custom_colors.accent = Some(hex);
    }

    fn handle_mouse_move(&mut self, x: f32, y: f32) {
        self.hover_pos = Some((x, y));
        if !self.mouse_tracked {
            self.mouse_tracked = true;
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            unsafe {
                let _ = TrackMouseEvent(&mut tme);
            }
        }
        match self.active_drag {
            Some(ActiveDrag::Slider {
                kind,
                track_left,
                track_w,
            }) => {
                self.apply_slider(kind, track_left, track_w, x);
                self.emit(false, false, false);
                self.render();
            }
            Some(ActiveDrag::ColorSv(r)) => {
                self.apply_color_sv(r, x, y);
                self.emit(false, false, false);
                self.render();
            }
            Some(ActiveDrag::ColorHue(r)) => {
                self.apply_color_hue(r, x);
                self.emit(false, false, false);
                self.render();
            }
            None => {
                // Only repaint when the hovered control actually changes (eliminates 1000Hz mouse GPU spikes)
                let cur_hit = self.hits.iter().rposition(|h| {
                    if h.in_content
                        && (y < self.content_clip.top || y > self.content_clip.bottom)
                    {
                        return false;
                    }
                    x >= h.rect.left && x <= h.rect.right && y >= h.rect.top && y <= h.rect.bottom
                });
                if cur_hit != self.last_hovered_hit {
                    self.last_hovered_hit = cur_hit;
                    self.render();
                }
            }
        }
    }

    fn handle_mouse_up(&mut self) {
        if self.active_drag.take().is_some() {
            unsafe {
                let _ = ReleaseCapture();
            }
            let _ = self.cfg.save();
            self.emit(false, false, false);
            self.render();
        }
    }

    fn handle_wheel(&mut self, delta: i32) {
        if self.category == SettingsCategory::Weather
            && self.city_dropdown_open
            && is_hov(self.hover_pos, self.city_dropdown_rect)
        {
            let max_off = CITY_PRESETS.len().saturating_sub(7) as isize;
            let step = if delta > 0 { -2isize } else { 2isize };
            self.city_dropdown_scroll =
                (self.city_dropdown_scroll as isize + step).clamp(0, max_off) as usize;
            self.render();
            return;
        }
        let step = -(delta as f32 / 120.0) * 44.0;
        self.scroll_y += step;
        self.clamp_scroll();
        self.render();
    }

    fn handle_char(&mut self, ch: char) {
        if self.focus == TextFieldFocus::None {
            return;
        }

        if ch == '\r' || ch == '\n' {
            if self.focus == TextFieldFocus::AccentHex {
                if self.accent_hex_buf.trim().is_empty() {
                    self.cfg.custom_colors.accent = None;
                } else if Color::from_hex(&self.accent_hex_buf).is_some() {
                    let normalized = if self.accent_hex_buf.starts_with('#') {
                        self.accent_hex_buf.to_uppercase()
                    } else {
                        format!("#{}", self.accent_hex_buf.to_uppercase())
                    };
                    self.accent_hex_buf = normalized.clone();
                    self.cfg.custom_colors.accent = Some(normalized);
                }
            }
            self.focus = TextFieldFocus::None;
            let _ = self.cfg.save();
            self.emit(false, false, false);
            self.render();
            return;
        }

        let max_len = match self.focus {
            TextFieldFocus::AccentHex => 7,
            TextFieldFocus::CustomGreeting => 40,
            _ => 28,
        };

        let target = match self.focus {
            TextFieldFocus::UserName => &mut self.cfg.user_name,
            TextFieldFocus::CustomGreeting => &mut self.cfg.custom_greeting,
            TextFieldFocus::AccentHex => &mut self.accent_hex_buf,
            TextFieldFocus::None => return,
        };

        if ch == '\u{8}' {
            target.pop();
        } else if !ch.is_control() && target.chars().count() < max_len {
            if self.focus == TextFieldFocus::AccentHex {
                if ch == '#' || ch.is_ascii_hexdigit() {
                    target.push(ch.to_ascii_uppercase());
                }
            } else {
                target.push(ch);
            }
        }

        if self.focus == TextFieldFocus::AccentHex {
            if self.accent_hex_buf.trim().is_empty() {
                self.cfg.custom_colors.accent = None;
            } else if Color::from_hex(&self.accent_hex_buf).is_some() {
                let normalized = if self.accent_hex_buf.starts_with('#') {
                    self.accent_hex_buf.clone()
                } else {
                    format!("#{}", self.accent_hex_buf)
                };
                self.cfg.custom_colors.accent = Some(normalized);
            }
        }

        let _ = self.cfg.save();
        self.emit(false, false, false);
        self.render();
    }
}

fn shell_open(target: &str) {
    let target_w = HSTRING::from(target);
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &target_w,
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

fn point_in_rect(x: f32, y: f32, r: D2D_RECT_F) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

fn is_hov(hover: Option<(f32, f32)>, r: D2D_RECT_F) -> bool {
    hover.map(|(x, y)| point_in_rect(x, y, r)).unwrap_or(false)
}

fn is_hov_in_clip(hover: Option<(f32, f32)>, r: D2D_RECT_F, clip: D2D_RECT_F) -> bool {
    hover
        .map(|(x, y)| point_in_rect(x, y, clip) && point_in_rect(x, y, r))
        .unwrap_or(false)
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsWindowState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *ptr;

    match msg {
        WM_PAINT => {
            let _ = ValidateRect(hwnd, None);
            state.render();
            LRESULT(0)
        }
        WM_APP_UPDATER_REDRAW => {
            state.render();
            LRESULT(0)
        }
        WM_SIZE => {
            let w = (lparam.0 & 0xFFFF) as u32;
            let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
            if w > 0 && h > 0 {
                let dpi = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
                state.dpi_scale = dpi;
                state.width = w as f32 / dpi;
                state.height = h as f32 / dpi;
                let _ = state.renderer.resize(w, h, dpi);
                state.clamp_scroll();
                state.render();
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32 / state.dpi_scale;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / state.dpi_scale;
            state.handle_mouse_move(x, y);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32 / state.dpi_scale;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / state.dpi_scale;
            state.handle_click(x, y);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            state.handle_mouse_up();
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
            state.handle_wheel(delta);
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                state.handle_char(ch);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == 0x1B {
                if state.focus != TextFieldFocus::None {
                    state.focus = TextFieldFocus::None;
                    state.render();
                } else {
                    let _ = DestroyWindow(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF).max(96) as f32 / 96.0;
            state.dpi_scale = new_dpi;
            let suggested = *(lparam.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            state.mouse_tracked = false;
            state.hover_pos = None;
            state.last_hovered_hit = None;
            state.render();
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            state.active_drag = None;
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let owned = Box::from_raw(ptr);
            owned.updater.set_settings_notify(None);
            owned.emit(false, false, true);
            drop(owned);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_rgb_roundtrip() {
        let orig = Color::from_rgb(56, 169, 232);
        let (h, s, v) = rgb_to_hsv(orig);
        let (r, g, b) = hsv_to_rgb(h, s, v);
        assert!((r as i32 - 56).abs() <= 2);
        assert!((g as i32 - 169).abs() <= 2);
        assert!((b as i32 - 232).abs() <= 2);
    }
}

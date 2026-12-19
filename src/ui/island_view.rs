use crate::config::i18n::I18n;
use crate::config::theme::ThemePalette;
use crate::config::{AppConfig, GreetingMode, IslandTab, TabTransition};
use crate::plugins::ui::PluginNode;
use crate::plugins::PluginManager;
use crate::providers::calendar::build_month_grid;
use crate::providers::media::{format_time, MediaSnapshot};
use crate::providers::notifications::NotificationsSnapshot;
use crate::providers::system::{format_speed, SystemSnapshot};
use crate::providers::weather::WeatherSnapshot;
use crate::ui::animation::IslandAnimator;
use crate::ui::d2d::{rect, D2DRenderer, TextAlign, TextStyle};
use crate::ui::icons;
use chrono::{Datelike, Local, Timelike};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

#[derive(Debug, Clone)]
pub enum UiAction {
    SelectTab(IslandTab),
    OpenSettings,
    HideIsland,
    DockToNotch,
    RestoreFromNotch,
    MediaPlayPause,
    MediaNext,
    MediaPrev,
    MediaSeekBack10,
    MediaSeekFwd10,
    MediaSeekBar { left: f32, width: f32 },
    MediaSeekToSecs(f64),
    MediaToggleLyrics,
    MediaLyricsRetry,
    CalendarPrevMonth,
    CalendarNextMonth,
    CalendarToday,
    NotificationDismiss(u32),
    NotificationsClear,
    PluginSelect(usize),
    PluginStep(i32),
    PluginAction { plugin_id: String, action_id: String },
    AudioSetVolume { left: f32, width: f32 },
    AudioToggleMute,
    AudioToggleDropdown,
    AudioSelectOutput(String),
    BrightnessSet { left: f32, width: f32 },
    QuickToggleWifi,
    QuickToggleBluetooth,
    QuickOpenMsSettings(String),
    QuickToggleLiveCaptions,
    QuickSetSection(usize),
    QuickToggleMicMute,
    QuickToggleColorMode,
    ClipboardCopy(u64),
    ClipboardClear,
    PingSetTarget(String),
    PingToggleRun,
    TimerToggleRun,
    TimerReset,
    TimerPreset(u32),
    TimerSetMode(bool),
    ColorCopyHex,
    ColorCopyRgb,
    ColorSelectHistory(usize),
    PickScreenColor,
    PluginReload,
    PluginOpenFolder,
    ScreenshotFull,
    ScreenshotRegion,
    ScreenshotSetDelay(u32),
    ScreenshotCopy,
    ScreenshotOpenFile,
    ScreenshotOpenFolder,
    ScreenshotToggleAutoCopy,
}

#[derive(Debug, Clone)]
pub struct HitBox {
    pub rect: D2D_RECT_F,
    pub action: UiAction,
}

impl HitBox {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.rect.left && x <= self.rect.right && y >= self.rect.top && y <= self.rect.bottom
    }
}

pub struct DeviceIconSet {
    pub mouse: Option<ID2D1Bitmap1>,
    pub headset: Option<ID2D1Bitmap1>,
    pub keyboard: Option<ID2D1Bitmap1>,
}

pub struct ViewContext<'a> {
    pub cfg: &'a AppConfig,
    pub i18n: &'a I18n,
    pub palette: &'a ThemePalette,
    pub anim: &'a IslandAnimator,
    pub active_tab: IslandTab,
    pub cal_year: i32,
    pub cal_month: u32,
    pub hover_pos: Option<(f32, f32)>,
    pub media: &'a MediaSnapshot,
    pub media_thumb: Option<&'a ID2D1Bitmap1>,
    pub media_art_color: Option<crate::config::theme::Color>,
    pub lyrics: &'a crate::providers::lyrics::LyricsSnapshot,
    pub lyrics_mode: bool,
    pub device_icons: &'a DeviceIconSet,
    pub team_logos: &'a std::collections::HashMap<String, ID2D1Bitmap1>,
    pub system: &'a SystemSnapshot,
    pub weather: &'a WeatherSnapshot,
    pub notifications: &'a NotificationsSnapshot,
    pub notif_scroll: usize,
    pub show_notif_peek: bool,
    pub screenshot_last: Option<&'a crate::providers::screenshot::ScreenshotResult>,
    pub screenshot_preview: Option<&'a ID2D1Bitmap1>,
    pub screenshot_copied_flash: bool,
    pub plugins: &'a PluginManager,
    pub quick_controls: &'a crate::providers::quick_controls::QuickControlsSnapshot,
    pub qc_section: usize,
    pub audio_dropdown_open: bool,
    pub docked_notch: bool,
    pub canvas_w: f32,
}

pub fn render_island(r: &D2DRenderer, ctx: &ViewContext<'_>) -> (D2D_RECT_F, Vec<HitBox>) {
    let mut hits = Vec::new();
    let vis = ctx.anim.visibility.value.clamp(0.0, 1.0);
    if vis <= 0.01 {
        return (rect(0.0, 0.0, 0.0, 0.0), hits);
    }

    let w = ctx.anim.width.value.max(40.0);
    let h = ctx.anim.height.value.max(4.0);
    let radius = ctx.anim.radius.value.min(h * 0.5).min(w * 0.5).max(2.0);
    let x = ((ctx.canvas_w - w) * 0.5 + ctx.cfg.horizontal_offset).round();
    let y = (ctx.anim.y_offset.value - (1.0 - vis) * 24.0).round();
    let bounds = rect(x, y, w, h);

    let expand = ctx.anim.expand.value.clamp(0.0, 1.0);
    if ctx.docked_notch && !ctx.show_notif_peek && expand < 0.08 {
        // Sleek top-attached teardrop notch flush with screen edge (y = 0)
        let notch_r = (h * 0.85).clamp(8.0, 16.0);
        let notch_draw = rect(x, y - notch_r, w, h + notch_r);
        let shadow_alpha = 0.24 * vis;
        r.fill_rounded_rect(
            rect(x - 1.5, y - notch_r, w + 3.0, h + notch_r + 2.0),
            notch_r + 1.5,
            crate::config::theme::Color::from_rgba(0, 0, 0, shadow_alpha),
        );

        let bg = ctx.palette.background.with_alpha(ctx.palette.background.a * vis);
        r.fill_rounded_rect(notch_draw, notch_r, bg);
        if ctx.cfg.border_width > 0.05 {
            r.stroke_rounded_rect(
                notch_draw,
                notch_r,
                ctx.cfg.border_width,
                ctx.palette.border.with_alpha(ctx.palette.border.a * vis),
            );
        }

        let peek_t = ((h - 12.0) / 10.0).clamp(0.0, 1.0);
        if peek_t < 0.55 {
            // Subtle centered pill grabber while tucked
            let bar_w = 22.0;
            let bar_h = 2.4;
            let bar_a = (1.0 - peek_t / 0.55) * 0.55 * vis;
            r.fill_rounded_rect(
                rect(x + (w - bar_w) * 0.5, y + h - 5.2, bar_w, bar_h),
                1.2,
                ctx.palette.text_secondary.with_alpha(bar_a),
            );
        }
        if peek_t > 0.25 {
            // Downward chevron fades in as the notch peeks down on hover
            let chev_a = ((peek_t - 0.25) / 0.75).clamp(0.0, 1.0) * vis;
            icons::draw_chevron_down(
                r,
                x + w * 0.5,
                y + h * 0.52,
                9.5,
                ctx.palette.text_primary.with_alpha(chev_a),
            );
        }

        hits.push(HitBox {
            rect: rect(x - 4.0, 0.0, w + 8.0, (y + h + 4.0).max(16.0)),
            action: UiAction::RestoreFromNotch,
        });
        return (bounds, hits);
    }

    // Subtle elevation shadow (2 clean concentric soft layers, no neon glow)
    let shadow_alpha = 0.22 * vis;
    r.fill_rounded_rect(
        rect(x - 2.0, y + 3.0, w + 4.0, h + 3.0),
        radius + 2.0,
        crate::config::theme::Color::from_rgba(0, 0, 0, shadow_alpha * 0.65),
    );
    r.fill_rounded_rect(
        rect(x - 1.0, y + 1.5, w + 2.0, h + 1.5),
        radius + 1.0,
        crate::config::theme::Color::from_rgba(0, 0, 0, shadow_alpha),
    );

    // Main Island Surface
    let is_liquid_glass = ctx.cfg.theme_preset == crate::config::theme::ThemePreset::LiquidGlass;
    let is_dark = ctx.cfg.color_mode == crate::config::theme::ColorMode::Dark;
    let bg = ctx.palette.background.with_alpha(ctx.palette.background.a * vis);
    r.fill_rounded_rect(bounds, radius, bg);

    if is_liquid_glass {
        // iOS Liquid Glass layered specular sheen + luminous inner refractive rim
        let sheen_h = (h * 0.44).clamp(14.0, 96.0);
        let sheen_col = if is_dark {
            crate::config::theme::Color::from_rgba(255, 255, 255, 0.085 * vis)
        } else {
            crate::config::theme::Color::from_rgba(255, 255, 255, 0.34 * vis)
        };
        let _glass_clip = r.push_rounded_clip(bounds, radius);
        r.fill_rounded_rect(rect(x, y, w, sheen_h), radius, sheen_col);
        // Subtle top-edge luminous specular highlight band
        r.fill_rounded_rect(
            rect(x + radius * 0.45, y + 1.0, (w - radius * 0.9).max(10.0), 1.6),
            0.8,
            crate::config::theme::Color::from_rgba(
                255,
                255,
                255,
                if is_dark { 0.36 * vis } else { 0.85 * vis },
            ),
        );
        if _glass_clip.is_some() {
            r.pop_clip();
        }
        // Inner refractive rim (1px inset)
        let inner_r = rect(x + 1.2, y + 1.2, (w - 2.4).max(4.0), (h - 2.4).max(4.0));
        r.stroke_rounded_rect(
            inner_r,
            (radius - 1.2).max(2.0),
            1.0,
            crate::config::theme::Color::from_rgba(
                255,
                255,
                255,
                if is_dark { 0.16 * vis } else { 0.62 * vis },
            ),
        );
    }

    if ctx.cfg.border_width > 0.05 {
        r.stroke_rounded_rect(
            bounds,
            radius,
            ctx.cfg.border_width,
            ctx.palette.border.with_alpha(ctx.palette.border.a * vis),
        );
    }

    // Clip inner content cleanly during morph or tab-slide transitions (zero layer cost when settled)
    let needs_clip = (expand > 0.01 && expand < 0.99)
        || (expand >= 0.99 && ctx.anim.tab_anim.value < 0.99);
    let _clip = if needs_clip {
        r.push_rounded_clip(bounds, radius)
    } else {
        None
    };

    if expand < 0.45 {
        let pill_alpha = ((0.45 - expand) / 0.45).clamp(0.0, 1.0) * vis;
        render_compact_pill(r, ctx, bounds, pill_alpha);
    }
    if expand > 0.25 {
        let panel_alpha = ((expand - 0.25) / 0.75).clamp(0.0, 1.0) * vis;
        render_expanded_panel(r, ctx, bounds, panel_alpha, &mut hits);
    } else if ctx.docked_notch && !ctx.show_notif_peek {
        hits.push(HitBox {
            rect: bounds,
            action: UiAction::RestoreFromNotch,
        });
    }

    if _clip.is_some() {
        r.pop_clip();
    }

    (bounds, hits)
}

fn format_greeting(cfg: &AppConfig, i18n: &I18n) -> String {
    match cfg.greeting_mode {
        GreetingMode::CustomOnly if !cfg.custom_greeting.trim().is_empty() => {
            cfg.custom_greeting.clone()
        }
        GreetingMode::TimeOfDay => {
            let hour = Local::now().hour();
            let prefix = match hour {
                5..=11 => i18n.t("greeting_morning"),
                12..=17 => i18n.t("greeting_afternoon"),
                18..=22 => i18n.t("greeting_evening"),
                _ => i18n.t("greeting_night"),
            };
            if cfg.user_name.trim().is_empty() {
                prefix.to_string()
            } else {
                format!("{prefix} {}", cfg.user_name.trim())
            }
        }
        _ => {
            let prefix = i18n.t("greeting_default");
            if cfg.user_name.trim().is_empty() {
                prefix.to_string()
            } else {
                format!("{prefix} {}", cfg.user_name.trim())
            }
        }
    }
}

fn render_compact_pill(r: &D2DRenderer, ctx: &ViewContext<'_>, b: D2D_RECT_F, alpha: f32) {
    let x = b.left;
    let y = b.top;
    let w = b.right - b.left;
    let h = b.bottom - b.top;
    let cy = y + h * 0.5;
    let fg = ctx.palette.text_primary.with_alpha(alpha);
    let fg_dim = ctx.palette.text_secondary.with_alpha(alpha);
    let accent = ctx.palette.accent.with_alpha(alpha);

    // 1. Rich 2-Line Notification Peek (Discord, WhatsApp, Telegram, etc.)
    if ctx.show_notif_peek {
        if let Some(peek) = &ctx.notifications.latest_peek {
            let badge_s = 28.0;
            let badge_r = rect(x + 12.0, cy - badge_s * 0.5, badge_s, badge_s);
            draw_app_badge(r, badge_r, 9.0, &peek.app_name, accent, alpha);

            let tx = badge_r.right + 10.0;
            let tw = (b.right - tx - 14.0).max(40.0);
            let title_text = if peek.title.is_empty() {
                peek.app_name.as_str()
            } else {
                peek.title.as_str()
            };
            let meta_right = format!("{}  •  {}", peek.app_name, peek.time_label);

            if peek.body.is_empty() {
                r.draw_text(
                    title_text,
                    rect(tx, y, tw - 76.0, h),
                    TextStyle::BodyMedium,
                    fg,
                    TextAlign::Left,
                    true,
                );
                r.draw_text(
                    &peek.time_label,
                    rect(b.right - 64.0, y, 50.0, h),
                    TextStyle::Micro,
                    fg_dim,
                    TextAlign::Right,
                    true,
                );
            } else {
                r.draw_text(
                    title_text,
                    rect(tx, y + 7.0, (tw - 92.0).max(60.0), 20.0),
                    TextStyle::BodyMedium,
                    fg,
                    TextAlign::Left,
                    true,
                );
                r.draw_text(
                    &meta_right,
                    rect(b.right - 104.0, y + 8.0, 90.0, 18.0),
                    TextStyle::Micro,
                    fg_dim,
                    TextAlign::Right,
                    true,
                );
                r.draw_text(
                    &peek.body,
                    rect(tx, y + 27.0, tw, 20.0),
                    TextStyle::Caption,
                    fg_dim,
                    TextAlign::Left,
                    true,
                );
            }
            return;
        }
    }

    // 2. Active Media Playing/Paused compact pill
    if ctx.media.has_session {
        let thumb_size = (h - 12.0).clamp(18.0, 26.0);
        let thumb_rect = rect(x + 10.0, cy - thumb_size * 0.5, thumb_size, thumb_size);
        if let Some(bmp) = ctx.media_thumb {
            r.draw_bitmap_rounded(bmp, thumb_rect, 6.0);
        } else {
            r.fill_rounded_rect(thumb_rect, 6.0, ctx.palette.surface.mul_alpha(alpha));
            icons::draw_play(r, thumb_rect.left + thumb_size * 0.5, cy, 8.0, accent);
        }

        let text_left = thumb_rect.right + 10.0;
        let eq_w = 24.0;
        r.draw_text(
            &ctx.media.title,
            rect(text_left, y, (w - (text_left - x) - eq_w - 12.0).max(20.0), h),
            TextStyle::BodyMedium,
            fg,
            TextAlign::Left,
            true,
        );

        icons::draw_equalizer(
            r,
            b.right - 26.0,
            cy,
            ctx.anim.eq_phase,
            ctx.media.is_playing,
            accent,
        );
        return;
    }

    // 3. Default Idle Greeting View ("Merhaba Efe" + time / plugin badge / optional stats)
    let now = Local::now();
    let time_str = if ctx.cfg.show_seconds {
        now.format("%H:%M:%S").to_string()
    } else {
        now.format("%H:%M").to_string()
    };

    // Subtle status dot on left
    r.fill_circle(x + 16.0, cy, 3.5, accent);

    let right_badge = if let Some(badge) = ctx.plugins.active_pill_badge() {
        badge.to_string()
    } else if ctx.cfg.show_system_in_pill {
        format!("CPU {:.0}%", ctx.system.cpu_percent)
    } else if ctx.weather.loaded {
        format!(
            "{}  {}",
            ctx.weather.format_temp(ctx.weather.temp_c, ctx.cfg.temp_unit),
            time_str
        )
    } else {
        time_str
    };

    let right_w = 88.0;
    let greeting = format_greeting(ctx.cfg, ctx.i18n);
    r.draw_text(
        &greeting,
        rect(x + 28.0, y, (w - right_w - 36.0).max(40.0), h),
        TextStyle::BodyMedium,
        fg,
        TextAlign::Left,
        true,
    );

    r.draw_text(
        &right_badge,
        rect(b.right - right_w - 14.0, y, right_w, h),
        TextStyle::Caption,
        fg_dim,
        TextAlign::Right,
        true,
    );
}

fn render_expanded_panel(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    b: D2D_RECT_F,
    alpha: f32,
    hits: &mut Vec<HitBox>,
) {
    let x = b.left;
    let y = b.top;
    let w = b.right - b.left;
    let h = b.bottom - b.top;

    let pad = 16.0;
    let nav_h = 34.0;
    let nav_y = y + 10.0;
    let hover_col = ctx.palette.surface_hover.mul_alpha(alpha);

    // Unified Top Monoline Icon Dock across all themes (enabled tabs + Control Center gear)
    let btn_s = 26.0;
    let dock_rect = rect(x + pad - 2.0, nav_y + 3.0, btn_s, btn_s);
    let dock_hovered = is_hovered(ctx.hover_pos, dock_rect);
    if dock_hovered {
        r.fill_rounded_rect(dock_rect, 6.0, hover_col);
    }
    let dock_col = if dock_hovered {
        ctx.palette.text_primary.with_alpha(alpha)
    } else if ctx.docked_notch {
        ctx.palette.accent.with_alpha(alpha)
    } else {
        ctx.palette.text_secondary.with_alpha(alpha)
    };
    if ctx.docked_notch {
        icons::draw_chevron_down(
            r,
            dock_rect.left + btn_s * 0.5,
            dock_rect.top + btn_s * 0.5,
            9.5,
            dock_col,
        );
    } else {
        icons::draw_chevron_up(
            r,
            dock_rect.left + btn_s * 0.5,
            dock_rect.top + btn_s * 0.5,
            9.5,
            dock_col,
        );
    }
    hits.push(HitBox {
        rect: dock_rect,
        action: if ctx.docked_notch {
            UiAction::RestoreFromNotch
        } else {
            UiAction::DockToNotch
        },
    });

    // Subtle far-right Hide button
    let hide_rect = rect(b.right - pad - btn_s + 2.0, nav_y + 3.0, btn_s, btn_s);
    let hide_hovered = is_hovered(ctx.hover_pos, hide_rect);
    if hide_hovered {
        r.fill_rounded_rect(hide_rect, 6.0, hover_col);
    }
    icons::draw_eye_off(
        r,
        hide_rect.left + btn_s * 0.5,
        hide_rect.top + btn_s * 0.5,
        12.5,
        if hide_hovered {
            ctx.palette.text_primary.with_alpha(alpha)
        } else {
            ctx.palette.text_secondary.with_alpha(0.65 * alpha)
        },
    );
    hits.push(HitBox {
        rect: hide_rect,
        action: UiAction::HideIsland,
    });

    // Monoline icon strip: all enabled tabs + ControlCenter gear at the right end
    let mut icon_tabs: Vec<IslandTab> = ctx.cfg.enabled_tabs.clone();
    if !icon_tabs.contains(&IslandTab::ControlCenter) {
        icon_tabs.push(IslandTab::ControlCenter);
    }
    let strip_left = dock_rect.right + 6.0;
    let strip_right = hide_rect.left - 6.0;
    let strip_w = (strip_right - strip_left).max(120.0);
    let count = icon_tabs.len().max(1) as f32;
    let slot_w = (strip_w / count).clamp(28.0, 48.0);
    let total_w = slot_w * count;
    let start_x = strip_left + (strip_w - total_w) * 0.5;

    for (i, tab) in icon_tabs.iter().enumerate() {
        let sx = start_x + i as f32 * slot_w;
        let ir = rect(
            sx + (slot_w - 30.0).max(0.0) * 0.5,
            nav_y + 1.0,
            30.0_f32.min(slot_w),
            28.0,
        );
        let active = *tab == ctx.active_tab;
        let hovered = is_hovered(ctx.hover_pos, ir);
        if hovered {
            r.fill_rounded_rect(ir, 7.0, hover_col);
        }
        let ic_col = if active || hovered {
            ctx.palette.text_primary.with_alpha(alpha)
        } else {
            ctx.palette.text_secondary.with_alpha(alpha)
        };
        let icx = (ir.left + ir.right) * 0.5;
        let icy = (ir.top + ir.bottom) * 0.5;
        icons::draw_tab_icon(r, *tab, icx, icy, 15.5, ic_col);

        if active {
            // Signature tiny dot under the active icon
            r.fill_circle(
                icx,
                ir.bottom + 3.0,
                1.9,
                ctx.palette.text_primary.with_alpha(alpha),
            );
        }
        hits.push(HitBox {
            rect: rect(sx, nav_y, slot_w, nav_h),
            action: UiAction::SelectTab(*tab),
        });
    }

    let div_y = nav_y + nav_h + 2.0;

    // Tab transition offset & alpha
    let t = ctx.anim.tab_anim.value.clamp(0.0, 1.0);
    let (dx, content_alpha) = match ctx.cfg.tab_transition {
        TabTransition::Slide => ((1.0 - t) * 18.0 * ctx.anim.tab_dir, alpha * t),
        TabTransition::Fade => (0.0, alpha * t),
        TabTransition::Scale => ((1.0 - t) * 6.0, alpha * t),
    };

    let content = rect(
        x + pad + dx,
        div_y + 12.0,
        w - pad * 2.0,
        (h - (div_y - y) - 24.0).max(80.0),
    );

    match ctx.active_tab {
        IslandTab::Overview => render_tab_overview(r, ctx, content, content_alpha, hits),
        IslandTab::Media => render_tab_media(r, ctx, content, content_alpha, hits),
        IslandTab::Calendar => render_tab_calendar(r, ctx, content, content_alpha, hits),
        IslandTab::System => render_tab_system(r, ctx, content, content_alpha),
        IslandTab::Weather => render_tab_weather(r, ctx, content, content_alpha),
        IslandTab::Notifications => render_tab_notifications(r, ctx, content, content_alpha, hits),
        IslandTab::Screenshot => render_tab_screenshot(r, ctx, content, content_alpha, hits),
        IslandTab::Plugins => render_tab_plugins(r, ctx, content, content_alpha, hits),
        IslandTab::ControlCenter => render_tab_control_center(r, ctx, content, content_alpha, hits),
    }
}

fn render_tab_overview(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    c: D2D_RECT_F,
    alpha: f32,
    hits: &mut Vec<HitBox>,
) {
    let fg = ctx.palette.text_primary.with_alpha(alpha);
    let dim = ctx.palette.text_secondary.with_alpha(alpha);
    let surf = ctx.palette.surface.with_alpha(ctx.palette.surface.a * alpha);
    let accent = ctx.palette.accent.with_alpha(alpha);
    let w = c.right - c.left;
    let now = Local::now();

    // Top row: Greeting + Clock/Date on left, Weather summary card on right
    let top_h = 84.0;
    let right_card_w = 178.0;
    let left_w = w - right_card_w - 12.0;

    // Greeting & Date
    let greeting = format_greeting(ctx.cfg, ctx.i18n);
    r.draw_text(
        &greeting,
        rect(c.left, c.top + 2.0, left_w, 24.0),
        TextStyle::Title,
        fg,
        TextAlign::Left,
        true,
    );

    let time_str = if ctx.cfg.show_seconds {
        now.format("%H:%M:%S").to_string()
    } else {
        now.format("%H:%M").to_string()
    };
    let months = ctx.i18n.list_split("months");
    let month_name = months
        .get((now.month() as usize).saturating_sub(1))
        .copied()
        .unwrap_or("");
    let date_str = format!("{} {} {}", now.day(), month_name, now.year());

    let clock_w = if ctx.cfg.show_seconds { 164.0 } else { 128.0 };
    draw_rolling_clock(
        r,
        ctx,
        rect(c.left, c.top + 30.0, clock_w, 44.0),
        &time_str,
        fg,
        alpha,
    );
    r.draw_text(
        &date_str,
        rect(
            c.left + clock_w + 4.0,
            c.top + 44.0,
            (left_w - clock_w - 4.0).max(40.0),
            24.0,
        ),
        TextStyle::Body,
        dim,
        TextAlign::Left,
        true,
    );

    // Right Weather mini-card
    let wcard = rect(c.right - right_card_w, c.top, right_card_w, top_h);
    r.fill_rounded_rect(wcard, 14.0, surf);
    if ctx.weather.loaded {
        icons::draw_weather_icon(
            r,
            wcard.left + 32.0,
            wcard.top + 36.0,
            34.0,
            ctx.weather.condition,
            accent,
            dim,
        );
        r.draw_text(
            &ctx.weather.format_temp(ctx.weather.temp_c, ctx.cfg.temp_unit),
            rect(wcard.left + 60.0, wcard.top + 10.0, 106.0, 30.0),
            TextStyle::MetricValue,
            fg,
            TextAlign::Right,
            true,
        );
        r.draw_text(
            ctx.i18n.t(ctx.weather.condition.i18n_key()),
            rect(wcard.left + 60.0, wcard.top + 40.0, 106.0, 18.0),
            TextStyle::Caption,
            dim,
            TextAlign::Right,
            true,
        );
        r.draw_text(
            &ctx.weather.city,
            rect(wcard.left + 12.0, wcard.top + 60.0, right_card_w - 24.0, 16.0),
            TextStyle::Micro,
            dim,
            TextAlign::Left,
            true,
        );
    } else {
        let msg = if ctx.weather.failed {
            ctx.i18n.t("weather_error")
        } else {
            ctx.i18n.t("weather_loading")
        };
        r.draw_text(msg, wcard, TextStyle::Caption, dim, TextAlign::Center, true);
    }

    // Middle strip: System Telemetry (CPU, RAM, Down, Up)
    let strip_y = c.top + top_h + 12.0;
    let strip_h = 54.0;
    let col_gap = 8.0;
    let col_w = (w - col_gap * 3.0) / 4.0;
    let metrics = [
        (
            ctx.i18n.t("system_cpu"),
            format!("{:.0}%", ctx.system.cpu_percent),
            accent,
        ),
        (
            ctx.i18n.t("system_ram"),
            format!("{:.1} GB", ctx.system.ram_used_gb),
            ctx.palette.success.with_alpha(alpha),
        ),
        (
            ctx.i18n.t("system_download"),
            format_speed(ctx.system.download_bps),
            ctx.palette.chart_down.with_alpha(alpha),
        ),
        (
            ctx.i18n.t("system_upload"),
            format_speed(ctx.system.upload_bps),
            ctx.palette.chart_up.with_alpha(alpha),
        ),
    ];

    for (i, (label, val, dot_color)) in metrics.iter().enumerate() {
        let mr = rect(c.left + i as f32 * (col_w + col_gap), strip_y, col_w, strip_h);
        r.fill_rounded_rect(mr, 12.0, surf);
        r.fill_circle(mr.left + 12.0, mr.top + 16.0, 3.0, *dot_color);
        r.draw_text(
            label,
            rect(mr.left + 20.0, mr.top + 8.0, col_w - 26.0, 16.0),
            TextStyle::Micro,
            dim,
            TextAlign::Left,
            true,
        );
        r.draw_text(
            val,
            rect(mr.left + 10.0, mr.top + 26.0, col_w - 20.0, 22.0),
            TextStyle::BodyMedium,
            fg,
            TextAlign::Left,
            true,
        );
    }

    // Bottom bar: Active Media Quick Bar (or subtle idle bar)
    let bot_y = strip_y + strip_h + 10.0;
    let bot_h = (c.bottom - bot_y).max(40.0);
    let bot_r = rect(c.left, bot_y, w, bot_h);
    r.fill_rounded_rect(bot_r, 12.0, surf);

    if ctx.media.has_session {
        let art_s = (bot_h - 10.0).clamp(24.0, 36.0);
        let art_r = rect(bot_r.left + 8.0, bot_r.top + (bot_h - art_s) * 0.5, art_s, art_s);
        if let Some(bmp) = ctx.media_thumb {
            r.draw_bitmap_rounded(bmp, art_r, 6.0);
        } else {
            r.fill_rounded_rect(art_r, 6.0, ctx.palette.surface_hover.mul_alpha(alpha));
        }

        let ctrl_w = 104.0;
        let tx = art_r.right + 10.0;
        let tw = (w - (tx - bot_r.left) - ctrl_w - 10.0).max(40.0);
        r.draw_text(
            &ctx.media.title,
            rect(tx, bot_r.top + 5.0, tw, 18.0),
            TextStyle::BodyMedium,
            fg,
            TextAlign::Left,
            true,
        );
        r.draw_text(
            &ctx.media.artist,
            rect(tx, bot_r.top + 22.0, tw, 15.0),
            TextStyle::Micro,
            dim,
            TextAlign::Left,
            true,
        );

        let cy = bot_r.top + bot_h * 0.5;
        let prev_r = rect(bot_r.right - 98.0, cy - 14.0, 28.0, 28.0);
        let play_r = rect(bot_r.right - 66.0, cy - 14.0, 28.0, 28.0);
        let next_r = rect(bot_r.right - 34.0, cy - 14.0, 28.0, 28.0);

        draw_icon_btn(r, ctx, prev_r, false, alpha, |r, cx, cy, col| {
            icons::draw_prev(r, cx, cy, 11.0, col);
        });
        draw_icon_btn(r, ctx, play_r, true, alpha, |r, cx, cy, col| {
            if ctx.media.is_playing {
                icons::draw_pause(r, cx, cy, 11.0, col);
            } else {
                icons::draw_play(r, cx, cy, 11.0, col);
            }
        });
        draw_icon_btn(r, ctx, next_r, false, alpha, |r, cx, cy, col| {
            icons::draw_next(r, cx, cy, 11.0, col);
        });

        hits.push(HitBox { rect: prev_r, action: UiAction::MediaPrev });
        hits.push(HitBox { rect: play_r, action: UiAction::MediaPlayPause });
        hits.push(HitBox { rect: next_r, action: UiAction::MediaNext });
    } else {
        r.draw_text(
            ctx.i18n.t("media_idle"),
            rect(bot_r.left + 14.0, bot_r.top, w - 28.0, bot_h),
            TextStyle::Caption,
            dim,
            TextAlign::Left,
            true,
        );
    }
}

fn render_tab_media(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    c: D2D_RECT_F,
    alpha: f32,
    hits: &mut Vec<HitBox>,
) {
    let fg = ctx.palette.text_primary.with_alpha(alpha);
    let dim = ctx.palette.text_secondary.with_alpha(alpha);
    let w = c.right - c.left;
    let h = c.bottom - c.top;

    if !ctx.media.has_session {
        r.draw_text(
            ctx.i18n.t("media_idle"),
            rect(c.left + 20.0, c.top + h * 0.34, w - 40.0, 24.0),
            TextStyle::Subtitle,
            fg,
            TextAlign::Center,
            true,
        );
        r.draw_text(
            ctx.i18n.t("media_idle_sub"),
            rect(c.left + 20.0, c.top + h * 0.34 + 26.0, w - 40.0, 20.0),
            TextStyle::Caption,
            dim,
            TextAlign::Center,
            true,
        );
        return;
    }

    let morph = ctx.anim.lyrics_morph.value.clamp(0.0, 1.0);
    if morph >= 0.99 {
        render_media_lyrics_mode(r, ctx, c, alpha, hits);
        return;
    }
    if morph > 0.01 {
        let mut dummy_hits = Vec::new();
        let norm_rect = rect(c.left, c.top - morph * 14.0, w, h);
        let lyr_rect = rect(c.left, c.top + (1.0 - morph) * 18.0, w, h);
        r.push_rect_clip(c);
        render_media_normal_view(
            r,
            ctx,
            norm_rect,
            alpha * (1.0 - morph),
            if ctx.lyrics_mode { &mut dummy_hits } else { hits },
        );
        render_media_lyrics_mode(
            r,
            ctx,
            lyr_rect,
            alpha * morph,
            if ctx.lyrics_mode { hits } else { &mut dummy_hits },
        );
        r.pop_rect_clip();
        return;
    }

    render_media_normal_view(r, ctx, c, alpha, hits);
}

fn render_media_normal_view(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    c: D2D_RECT_F,
    alpha: f32,
    hits: &mut Vec<HitBox>,
) {
    // Unified WinUI 3 adaptive media player standard across all themes
    render_media_winui3_view(r, ctx, c, alpha, hits);
}

#[allow(dead_code)]
fn _render_media_legacy_unused(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    c: D2D_RECT_F,
    alpha: f32,
    hits: &mut Vec<HitBox>,
) {
    let fg = ctx.palette.text_primary.with_alpha(alpha);
    let dim = ctx.palette.text_secondary.with_alpha(alpha);
    let surf = ctx.palette.surface.with_alpha(ctx.palette.surface.a * alpha);
    let w = c.right - c.left;
    let h = c.bottom - c.top;

    // Resolve dynamic thumbnail-tinted palette
    let dark_mode = ctx.cfg.color_mode == crate::config::theme::ColorMode::Dark;
    let dominant = ctx.media_art_color.unwrap_or(ctx.palette.accent);
    let (art_card_bg, _lyrics_bg, art_accent) =
        crate::config::theme::Color::media_art_palette(dominant, dark_mode);
    let card_bg = art_card_bg.with_alpha(alpha);
    let tint_accent = art_accent.with_alpha(alpha);

    // Cohesive thumbnail-tinted Media canvas
    let canvas = rect(c.left, c.top, w, h);
    r.fill_rounded_rect(canvas, 16.0, card_bg);
    r.stroke_rounded_rect(canvas, 16.0, 1.0, tint_accent.with_alpha(alpha * 0.20));

    // Left: Floating rounded cover art with subtle elevation shadow
    let pad = 16.0;
    let art_size = (h - pad * 2.0).clamp(112.0, 144.0);
    let art_x = c.left + pad;
    let art_y = c.top + (h - art_size) * 0.5;
    let art_r = rect(art_x, art_y, art_size, art_size);

    r.fill_rounded_rect(
        rect(art_x - 2.0, art_y + 4.0, art_size + 4.0, art_size + 3.0),
        15.0,
        crate::config::theme::Color::from_rgba(0, 0, 0, 0.28 * alpha),
    );
    if let Some(bmp) = ctx.media_thumb {
        r.draw_bitmap_rounded(bmp, art_r, 13.0);
    } else {
        r.fill_rounded_rect(art_r, 13.0, surf);
        icons::draw_play(
            r,
            art_r.left + art_size * 0.5,
            art_r.top + art_size * 0.5,
            24.0,
            dim,
        );
    }
    r.stroke_rounded_rect(
        art_r,
        13.0,
        1.0,
        crate::config::theme::Color::from_rgba(255, 255, 255, 0.14 * alpha),
    );

    // Right column: Title + Artist + Mic Lyrics icon -> Clean Scrubber -> Transport
    let rx = art_r.right + 18.0;
    let rw = (c.right - pad - rx).max(160.0);

    // Floating Lyrics Mic icon button (top-right)
    let mic_d = 30.0;
    let mic_r = rect(c.right - pad - mic_d, art_y, mic_d, mic_d);
    let mic_hov = is_hovered(ctx.hover_pos, mic_r);
    r.fill_circle(
        mic_r.left + mic_d * 0.5,
        mic_r.top + mic_d * 0.5,
        mic_d * 0.5,
        if mic_hov {
            tint_accent.with_alpha(alpha * 0.24)
        } else {
            crate::config::theme::Color::from_rgba(255, 255, 255, if dark_mode { 0.08 } else { 0.35 } * alpha)
        },
    );
    icons::draw_lyrics_mic(
        r,
        mic_r.left + mic_d * 0.5,
        mic_r.top + mic_d * 0.5,
        14.0,
        if mic_hov { tint_accent } else { fg },
    );
    hits.push(HitBox {
        rect: mic_r,
        action: UiAction::MediaToggleLyrics,
    });

    // 1. Track Title & Artist
    r.draw_text(
        &ctx.media.title,
        rect(rx, art_y + 2.0, (rw - mic_d - 10.0).max(80.0), 24.0),
        TextStyle::Title,
        fg,
        TextAlign::Left,
        true,
    );
    let artist_line = if ctx.media.artist.trim().is_empty() {
        "—"
    } else {
        ctx.media.artist.as_str()
    };
    r.draw_text(
        artist_line,
        rect(rx, art_y + 28.0, (rw - mic_d - 10.0).max(80.0), 20.0),
        TextStyle::Body,
        dim,
        TextAlign::Left,
        true,
    );

    // 2. Clean Scrubbing Track tinted with album art accent
    let track_y = art_y + art_size * 0.50;
    let hit_bar_r = rect(rx, track_y - 10.0, rw, 24.0);
    let track_hovered = is_hovered(ctx.hover_pos, hit_bar_r);
    let bar_h = if track_hovered { 5.5 } else { 3.5 };
    let bar_top = track_y + (6.0 - bar_h) * 0.5;
    let bar_r = rect(rx, bar_top, rw, bar_h);

    let live_pos = ctx.media.live_position_secs();
    let ratio = if ctx.media.duration_secs > 0.1 {
        (live_pos / ctx.media.duration_secs).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    let track_bg = if dark_mode {
        crate::config::theme::Color::from_rgba(255, 255, 255, 0.16 * alpha)
    } else {
        crate::config::theme::Color::from_rgba(0, 0, 0, 0.12 * alpha)
    };
    r.fill_rounded_rect(bar_r, bar_h * 0.5, track_bg);
    if ratio > 0.004 {
        r.fill_rounded_rect(
            rect(rx, bar_top, (rw * ratio).max(bar_h), bar_h),
            bar_h * 0.5,
            tint_accent,
        );
    }
    if track_hovered {
        r.fill_circle(rx + rw * ratio, bar_top + bar_h * 0.5, 5.5, fg);
    }

    hits.push(HitBox {
        rect: hit_bar_r,
        action: UiAction::MediaSeekBar {
            left: rx,
            width: rw,
        },
    });

    // Timestamps directly under the track
    r.draw_text(
        &format_time(live_pos),
        rect(rx, track_y + 10.0, 70.0, 15.0),
        TextStyle::Micro,
        dim,
        TextAlign::Left,
        true,
    );
    r.draw_text(
        &format_time(ctx.media.duration_secs),
        rect(rx + rw - 70.0, track_y + 10.0, 70.0, 15.0),
        TextStyle::Micro,
        dim,
        TextAlign::Right,
        true,
    );

    // 3. Balanced Transport Controls + Prominent Play/Pause Circle
    let ctrl_cy = art_r.bottom - 18.0;
    let mid_x = rx + rw * 0.5;
    let play_d = 40.0;
    let side_d = 32.0;

    let back10_r = rect(mid_x - 104.0 - side_d * 0.5, ctrl_cy - side_d * 0.5, side_d, side_d);
    let prev_r = rect(mid_x - 54.0 - side_d * 0.5, ctrl_cy - side_d * 0.5, side_d, side_d);
    let play_r = rect(mid_x - play_d * 0.5, ctrl_cy - play_d * 0.5, play_d, play_d);
    let next_r = rect(mid_x + 54.0 - side_d * 0.5, ctrl_cy - side_d * 0.5, side_d, side_d);
    let fwd10_r = rect(mid_x + 104.0 - side_d * 0.5, ctrl_cy - side_d * 0.5, side_d, side_d);

    draw_ghost_circle_btn(r, ctx, back10_r, false, alpha, |r, cx, cy, col| {
        icons::draw_skip_back_10(r, cx, cy, 13.0, col);
    });
    draw_ghost_circle_btn(r, ctx, prev_r, false, alpha, |r, cx, cy, col| {
        icons::draw_prev(r, cx, cy, 13.0, col);
    });

    // Play/Pause circle tinted with album art accent
    let play_fg = if art_accent.luminance() > 0.52 {
        crate::config::theme::Color::from_rgba(14, 16, 20, alpha)
    } else {
        crate::config::theme::Color::from_rgba(255, 255, 255, alpha)
    };
    r.fill_circle(mid_x, ctrl_cy, play_d * 0.5, tint_accent);
    if ctx.media.is_playing {
        icons::draw_pause(r, mid_x, ctrl_cy, 14.0, play_fg);
    } else {
        icons::draw_play(r, mid_x + 1.0, ctrl_cy, 14.0, play_fg);
    }

    draw_ghost_circle_btn(r, ctx, next_r, false, alpha, |r, cx, cy, col| {
        icons::draw_next(r, cx, cy, 13.0, col);
    });
    draw_ghost_circle_btn(r, ctx, fwd10_r, false, alpha, |r, cx, cy, col| {
        icons::draw_skip_fwd_10(r, cx, cy, 13.0, col);
    });

    hits.push(HitBox { rect: back10_r, action: UiAction::MediaSeekBack10 });
    hits.push(HitBox { rect: prev_r, action: UiAction::MediaPrev });
    hits.push(HitBox { rect: play_r, action: UiAction::MediaPlayPause });
    hits.push(HitBox { rect: next_r, action: UiAction::MediaNext });
    hits.push(HitBox { rect: fwd10_r, action: UiAction::MediaSeekFwd10 });
}

fn render_media_lyrics_mode(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    c: D2D_RECT_F,
    alpha: f32,
    hits: &mut Vec<HitBox>,
) {
    use crate::providers::lyrics::LyricsStatus;

    let w = c.right - c.left;
    let h = c.bottom - c.top;
    let dark_mode = ctx.cfg.color_mode == crate::config::theme::ColorMode::Dark;
    let dominant = ctx.media_art_color.unwrap_or(ctx.palette.accent);
    let is_winui3 = true;
    let (_card_bg, lyrics_bg, art_accent) =
        crate::config::theme::Color::media_art_palette(dominant, dark_mode);

    let white = if is_winui3 {
        ctx.palette.text_primary.mul_alpha(alpha)
    } else {
        crate::config::theme::Color::from_rgba(255, 255, 255, alpha)
    };
    let soft_white = if is_winui3 {
        ctx.palette.text_secondary.mul_alpha(alpha)
    } else {
        crate::config::theme::Color::from_rgba(255, 255, 255, 0.62 * alpha)
    };
    let winui_accent = art_accent.with_alpha(alpha);

    // Lyrics canvas: WinUI 3 Fluent card vs classic full-bleed Spotify wash
    let canvas = rect(c.left, c.top, w, h);
    if is_winui3 {
        r.fill_rounded_rect(canvas, 12.0, ctx.palette.surface.mul_alpha(alpha));
        r.stroke_rounded_rect(canvas, 12.0, 1.0, ctx.palette.border.mul_alpha(alpha));
    } else {
        r.fill_rounded_rect(canvas, 16.0, lyrics_bg.with_alpha(alpha));
        r.stroke_rounded_rect(
            canvas,
            16.0,
            1.0,
            crate::config::theme::Color::from_rgba(255, 255, 255, 0.10 * alpha),
        );
    }

    // 1. Minimal Borderless Top Header Strip (38px)
    let hdr_h = 38.0;
    let thumb_s = 26.0;
    let thumb_r = rect(c.left + 12.0, c.top + 6.0, thumb_s, thumb_s);
    if let Some(bmp) = ctx.media_thumb {
        r.draw_bitmap_rounded(bmp, thumb_r, 6.0);
    } else {
        r.fill_rounded_rect(
            thumb_r,
            6.0,
            crate::config::theme::Color::from_rgba(255, 255, 255, 0.14 * alpha),
        );
        icons::draw_play(r, thumb_r.left + thumb_s * 0.5, thumb_r.top + thumb_s * 0.5, 8.0, white);
    }

    // Compact controls on right: Prev, Play/Pause, Next, Active Mic Icon
    let btn_y = c.top + 19.0;
    let mic_cx = c.right - 22.0;
    let next_cx = mic_cx - 32.0;
    let play_cx = next_cx - 28.0;
    let prev_cx = play_cx - 28.0;

    let mic_r = rect(mic_cx - 13.0, btn_y - 13.0, 26.0, 26.0);
    let prev_r = rect(prev_cx - 12.0, btn_y - 12.0, 24.0, 24.0);
    let play_r = rect(play_cx - 12.0, btn_y - 12.0, 24.0, 24.0);
    let next_r = rect(next_cx - 12.0, btn_y - 12.0, 24.0, 24.0);

    let pill_tint = if dark_mode {
        crate::config::theme::Color::from_rgba(255, 255, 255, 0.14 * alpha)
    } else {
        ctx.palette.surface_hover.mul_alpha(alpha)
    };
    let active_pill_tint = if dark_mode {
        crate::config::theme::Color::from_rgba(255, 255, 255, 0.22 * alpha)
    } else {
        ctx.palette.surface_hover.mul_alpha(alpha)
    };

    // Active Lyrics Mic icon (highlighted pill)
    r.fill_circle(mic_cx, btn_y, 13.0, active_pill_tint);
    icons::draw_lyrics_mic(r, mic_cx, btn_y, 13.0, white);
    hits.push(HitBox {
        rect: mic_r,
        action: UiAction::MediaToggleLyrics,
    });

    if is_hovered(ctx.hover_pos, prev_r) {
        r.fill_circle(prev_cx, btn_y, 12.0, pill_tint);
    }
    icons::draw_prev(r, prev_cx, btn_y, 9.5, white);
    hits.push(HitBox { rect: prev_r, action: UiAction::MediaPrev });

    r.fill_circle(
        play_cx,
        btn_y,
        12.0,
        if is_winui3 { winui_accent } else { white },
    );
    let dark_ink = if is_winui3 {
        if winui_accent.luminance() > 0.42 {
            crate::config::theme::Color::from_rgba(16, 18, 22, alpha)
        } else {
            crate::config::theme::Color::from_rgba(250, 252, 255, alpha)
        }
    } else {
        lyrics_bg.with_alpha(alpha)
    };
    if ctx.media.is_playing {
        icons::draw_pause(r, play_cx, btn_y, 9.5, dark_ink);
    } else {
        icons::draw_play(r, play_cx + 1.0, btn_y, 9.5, dark_ink);
    }
    hits.push(HitBox { rect: play_r, action: UiAction::MediaPlayPause });

    if is_hovered(ctx.hover_pos, next_r) {
        r.fill_circle(next_cx, btn_y, 12.0, pill_tint);
    }
    icons::draw_next(r, next_cx, btn_y, 9.5, white);
    hits.push(HitBox { rect: next_r, action: UiAction::MediaNext });

    // Track title + live time
    let live_pos = ctx.media.live_position_secs();
    let text_x = thumb_r.right + 10.0;
    let text_w = (prev_r.left - text_x - 8.0).max(60.0);
    r.draw_text(
        &ctx.media.title,
        rect(text_x, c.top + 5.0, text_w, 16.0),
        TextStyle::Caption,
        white,
        TextAlign::Left,
        true,
    );
    let sub_line = if ctx.media.artist.trim().is_empty() {
        format!("{} / {}", format_time(live_pos), format_time(ctx.media.duration_secs))
    } else {
        format!("{}  ·  {}", ctx.media.artist.trim(), format_time(live_pos))
    };
    r.draw_text(
        &sub_line,
        rect(text_x, c.top + 20.0, text_w, 13.0),
        TextStyle::Micro,
        soft_white,
        TextAlign::Left,
        true,
    );

    // Razor-thin translucent progress bar under header
    let ratio = if ctx.media.duration_secs > 0.1 {
        (live_pos / ctx.media.duration_secs).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let bar_x = c.left + 12.0;
    let bar_w = (w - 24.0).max(40.0);
    let bar_y = c.top + hdr_h;
    r.fill_rounded_rect(
        rect(bar_x, bar_y, bar_w, 2.0),
        1.0,
        ctx.palette.border.mul_alpha(alpha),
    );
    if ratio > 0.004 {
        r.fill_rounded_rect(
            rect(bar_x, bar_y, (bar_w * ratio).max(4.0), 2.0),
            1.0,
            if is_winui3 { winui_accent } else { white },
        );
    }
    hits.push(HitBox {
        rect: rect(bar_x, bar_y - 5.0, bar_w, 9.0),
        action: UiAction::MediaSeekBar {
            left: bar_x,
            width: bar_w,
        },
    });

    // 2. Spotify-Style Borderless Typography-First Lyrics Stage
    let stage = rect(c.left + 4.0, bar_y + 5.0, w - 8.0, (c.bottom - bar_y - 9.0).max(60.0));
    let stage_h = stage.bottom - stage.top;

    match ctx.lyrics.status {
        LyricsStatus::Idle | LyricsStatus::Loading => {
            r.draw_text(
                ctx.i18n.t("media_lyrics_loading"),
                stage,
                TextStyle::Body,
                soft_white,
                TextAlign::Center,
                true,
            );
            return;
        }
        LyricsStatus::NotFound => {
            r.draw_text(
                ctx.i18n.t("media_lyrics_empty"),
                rect(stage.left + 16.0, stage.top + stage_h * 0.32, w - 40.0, 22.0),
                TextStyle::Body,
                soft_white,
                TextAlign::Center,
                true,
            );
            let retry_w = 104.0;
            let retry_r = rect(
                stage.left + (stage.right - stage.left - retry_w) * 0.5,
                stage.top + stage_h * 0.32 + 30.0,
                retry_w,
                28.0,
            );
            r.fill_rounded_rect(retry_r, 8.0, active_pill_tint);
            r.draw_text(
                ctx.i18n.t("media_lyrics_retry"),
                retry_r,
                TextStyle::Caption,
                white,
                TextAlign::Center,
                true,
            );
            hits.push(HitBox {
                rect: retry_r,
                action: UiAction::MediaLyricsRetry,
            });
            return;
        }
        LyricsStatus::Ready => {}
    }

    let lines = &ctx.lyrics.lines;
    let active_idx = ctx.lyrics.active_index(live_pos).unwrap_or(0);
    let scroll_f = ctx.anim.lyrics_scroll.value;
    let row_h = 34.0;
    let center_y = stage.top + stage_h * 0.48;

    r.push_rect_clip(stage);
    for (i, line) in lines.iter().enumerate() {
        let delta = i as f32 - scroll_f;
        let ly = center_y + delta * row_h - row_h * 0.5;
        if ly + row_h < stage.top - 4.0 || ly > stage.bottom + 4.0 {
            continue;
        }

        let is_active = i == active_idx;
        let is_past = i < active_idx;
        let dist = delta.abs();
        let line_r = rect(stage.left + 12.0, ly, (stage.right - stage.left - 24.0).max(80.0), row_h);
        let hov = is_hovered(ctx.hover_pos, line_r)
            && ctx
                .hover_pos
                .map(|(_, py)| py >= stage.top && py <= stage.bottom)
                .unwrap_or(false);

        // Subtle hover highlight pill + timestamp preview on right
        if hov {
            r.fill_rounded_rect(
                rect(line_r.left - 8.0, line_r.top + 1.0, (line_r.right - line_r.left) + 16.0, row_h - 2.0),
                9.0,
                pill_tint,
            );
        }

        // Pure Spotify typography hierarchy: theme-aware primary/secondary text for both Dark & Light modes
        let line_alpha = if is_active {
            alpha
        } else if hov {
            alpha * 0.94
        } else if is_past {
            alpha * (0.38 - dist * 0.08).clamp(0.16, 0.36)
        } else {
            alpha * (0.62 - dist * 0.16).clamp(0.22, 0.58)
        };

        let text_col = ctx.palette.text_primary.with_alpha(line_alpha);
        let text_w = if hov {
            (line_r.right - line_r.left - 44.0).max(60.0)
        } else {
            line_r.right - line_r.left
        };
        r.draw_text(
            &line.text,
            rect(line_r.left, line_r.top, text_w, row_h),
            if is_active {
                TextStyle::Title
            } else {
                TextStyle::Subtitle
            },
            text_col,
            TextAlign::Left,
            true,
        );
        if hov {
            r.draw_text(
                &format_time(line.start_secs),
                rect(line_r.right - 40.0, line_r.top, 40.0, row_h),
                TextStyle::Micro,
                ctx.palette.text_secondary.with_alpha(0.75 * alpha),
                TextAlign::Right,
                true,
            );
        }

        let hit_top = line_r.top.max(stage.top);
        let hit_bot = line_r.bottom.min(stage.bottom);
        if hit_bot > hit_top + 2.0 {
            hits.push(HitBox {
                rect: D2D_RECT_F {
                    left: line_r.left,
                    top: hit_top,
                    right: line_r.right,
                    bottom: hit_bot,
                },
                action: UiAction::MediaSeekToSecs(line.start_secs),
            });
        }
    }
    r.pop_rect_clip();

    if !ctx.lyrics.source_label.is_empty() {
        r.draw_text(
            &ctx.lyrics.source_label,
            rect(c.right - 134.0, c.bottom - 18.0, 122.0, 14.0),
            TextStyle::Micro,
            ctx.palette.text_secondary.with_alpha(0.48 * alpha),
            TextAlign::Right,
            true,
        );
    }
}

fn render_tab_calendar(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    c: D2D_RECT_F,
    alpha: f32,
    hits: &mut Vec<HitBox>,
) {
    let fg = ctx.palette.text_primary.with_alpha(alpha);
    let dim = ctx.palette.text_secondary.with_alpha(alpha);
    let accent = ctx.palette.accent.with_alpha(alpha);
    let now = Local::now();

    // Left Editorial Day Column (no clunky nested box — separated by a clean 1px vertical hairline)
    let left_w = 156.0;
    let div_x = c.left + left_w;
    r.draw_line(
        div_x,
        c.top + 6.0,
        div_x,
        c.bottom - 6.0,
        1.0,
        ctx.palette.border.with_alpha(ctx.palette.border.a * alpha),
    );

    let weekdays_full = ctx.i18n.list_split("weekdays_full");
    let wd_idx = now.weekday().num_days_from_monday() as usize;
    let wd_name = weekdays_full.get(wd_idx).copied().unwrap_or("");
    let months = ctx.i18n.list_split("months");
    let today_month = months
        .get((now.month() as usize).saturating_sub(1))
        .copied()
        .unwrap_or("");

    // Uppercase Accent Weekday
    r.draw_text(
        wd_name,
        rect(c.left + 2.0, c.top + 8.0, left_w - 14.0, 16.0),
        TextStyle::SectionLabel,
        accent,
        TextAlign::Left,
        true,
    );

    // Hero Day Number (46px Bold)
    r.draw_text(
        &now.day().to_string(),
        rect(c.left, c.top + 26.0, left_w - 14.0, 56.0),
        TextStyle::HeroDay,
        fg,
        TextAlign::Left,
        true,
    );

    // Month & Year
    r.draw_text(
        &format!("{today_month} {}", now.year()),
        rect(c.left + 2.0, c.top + 86.0, left_w - 14.0, 20.0),
        TextStyle::Body,
        dim,
        TextAlign::Left,
        true,
    );

    // Subtle Live Clock at bottom-left
    let time_str = if ctx.cfg.show_seconds {
        now.format("%H:%M:%S").to_string()
    } else {
        now.format("%H:%M").to_string()
    };
    r.draw_text(
        &time_str,
        rect(c.left + 2.0, c.bottom - 34.0, left_w - 14.0, 26.0),
        TextStyle::MetricValue,
        fg,
        TextAlign::Left,
        true,
    );

    // Show clean "Today" return link ONLY when browsing a different month
    if ctx.cal_year != now.year() || ctx.cal_month != now.month() {
        let today_r = rect(c.left + 2.0, c.top + 114.0, 68.0, 24.0);
        let hovered = is_hovered(ctx.hover_pos, today_r);
        r.fill_rounded_rect(
            today_r,
            6.0,
            if hovered {
                ctx.palette.surface_hover.mul_alpha(alpha)
            } else {
                ctx.palette.surface.mul_alpha(alpha)
            },
        );
        r.draw_text(
            ctx.i18n.t("calendar_today"),
            today_r,
            TextStyle::Caption,
            accent,
            TextAlign::Center,
            true,
        );
        hits.push(HitBox {
            rect: today_r,
            action: UiAction::CalendarToday,
        });
    }

    // Right Column: Crisp Swiss Monthly Grid
    let cal_x = div_x + 18.0;
    let cal_w = (c.right - cal_x).max(200.0);
    let grid = build_month_grid(ctx.cal_year, ctx.cal_month);
    let view_month = months
        .get((ctx.cal_month as usize).saturating_sub(1))
        .copied()
        .unwrap_or("");
    let header_title = format!("{view_month} {}", ctx.cal_year);

    // Header: Left-aligned Month + Year, Right-aligned Ghost Vector Chevrons
    r.draw_text(
        &header_title,
        rect(cal_x + 4.0, c.top + 2.0, cal_w - 64.0, 26.0),
        TextStyle::Subtitle,
        fg,
        TextAlign::Left,
        true,
    );

    let prev_btn = rect(c.right - 56.0, c.top + 2.0, 26.0, 26.0);
    let next_btn = rect(c.right - 26.0, c.top + 2.0, 26.0, 26.0);
    draw_ghost_circle_btn(r, ctx, prev_btn, false, alpha, |r, cx, cy, col| {
        icons::draw_chevron_left(r, cx, cy, 9.0, col);
    });
    draw_ghost_circle_btn(r, ctx, next_btn, false, alpha, |r, cx, cy, col| {
        icons::draw_chevron_right(r, cx, cy, 9.0, col);
    });
    hits.push(HitBox { rect: prev_btn, action: UiAction::CalendarPrevMonth });
    hits.push(HitBox { rect: next_btn, action: UiAction::CalendarNextMonth });

    // Weekday row + crisp subtle underline
    let cell_w = cal_w / 7.0;
    let weekdays = ctx.i18n.list_split("weekdays_short");
    let wd_y = c.top + 32.0;
    for (i, wd) in weekdays.iter().take(7).enumerate() {
        let is_weekend = i >= 5;
        let col_wd = if is_weekend {
            dim.with_alpha(alpha * 0.72)
        } else {
            dim
        };
        r.draw_text(
            wd,
            rect(cal_x + i as f32 * cell_w, wd_y, cell_w, 18.0),
            TextStyle::Micro,
            col_wd,
            TextAlign::Center,
            true,
        );
    }
    r.draw_line(
        cal_x + 4.0,
        wd_y + 21.0,
        c.right - 4.0,
        wd_y + 21.0,
        1.0,
        ctx.palette.border.with_alpha(ctx.palette.border.a * alpha * 0.7),
    );

    // Day cells with perfect circular Today indicator & subtle hover circle
    let grid_top = wd_y + 25.0;
    let row_h = ((c.bottom - grid_top) / 6.0).clamp(20.0, 27.0);
    for (idx, cell) in grid.cells.iter().enumerate() {
        let col = idx % 7;
        let row = idx / 7;
        let cr = rect(
            cal_x + col as f32 * cell_w,
            grid_top + row as f32 * row_h,
            cell_w,
            row_h,
        );
        let cx = (cr.left + cr.right) * 0.5;
        let cy = (cr.top + cr.bottom) * 0.5;

        if cell.is_today {
            r.fill_circle(cx, cy, 11.5, accent);
            r.draw_text(
                &cell.day.to_string(),
                cr,
                TextStyle::Caption,
                ctx.palette.accent_text.with_alpha(alpha),
                TextAlign::Center,
                true,
            );
        } else {
            if is_hovered(ctx.hover_pos, cr) && cell.in_current_month {
                r.fill_circle(cx, cy, 11.5, ctx.palette.surface_hover.mul_alpha(alpha));
            }
            let is_weekend = col >= 5;
            let col_txt = if !cell.in_current_month {
                dim.with_alpha(alpha * 0.32)
            } else if is_weekend {
                dim.with_alpha(alpha * 0.85)
            } else {
                fg
            };
            r.draw_text(
                &cell.day.to_string(),
                cr,
                TextStyle::Caption,
                col_txt,
                TextAlign::Center,
                true,
            );
        }
    }
}

fn render_tab_system(r: &D2DRenderer, ctx: &ViewContext<'_>, c: D2D_RECT_F, alpha: f32) {
    let fg = ctx.palette.text_primary.with_alpha(alpha);
    let dim = ctx.palette.text_secondary.with_alpha(alpha);
    let surf = ctx.palette.surface.with_alpha(ctx.palette.surface.a * alpha);
    let gap = 10.0;
    let cw = (c.right - c.left - gap) * 0.5;
    let ch = (c.bottom - c.top - gap) * 0.5;

    let ram_pct_val = if ctx.cfg.smooth_metrics {
        ctx.anim.ram_pct_display.value.clamp(0.0, 100.0)
    } else {
        ctx.system.ram_percent
    };
    let cpu_txt = format!("{:.1}%", ctx.system.cpu_percent);
    let ram_txt = format!(
        "{:.1} / {:.1} GB",
        ctx.system.ram_used_gb, ctx.system.ram_total_gb
    );
    let down_txt = format_speed(ctx.system.download_bps);
    let up_txt = format_speed(ctx.system.upload_bps);

    // 1. CPU
    let r_cpu = rect(c.left, c.top, cw, ch);
    r.fill_rounded_rect(r_cpu, 14.0, surf);
    icons::draw_cpu_icon(r, r_cpu.left + 20.0, r_cpu.top + 18.0, 12.0, dim);
    r.draw_text(
        ctx.i18n.t("system_cpu"),
        rect(r_cpu.left + 32.0, r_cpu.top + 10.0, cw - 44.0, 16.0),
        TextStyle::Caption,
        dim,
        TextAlign::Left,
        true,
    );
    draw_metric_ticker(
        r,
        ctx,
        rect(r_cpu.left + 14.0, r_cpu.top + 28.0, cw - 28.0, 26.0),
        &ctx.anim.cpu_ticker,
        &cpu_txt,
        fg,
        alpha,
    );
    r.draw_sparkline(
        rect(r_cpu.left + 14.0, r_cpu.bottom - 30.0, cw - 28.0, 20.0),
        &ctx.system.cpu_history,
        100.0,
        ctx.palette.accent.with_alpha(alpha),
    );

    // 2. RAM
    let r_ram = rect(c.left + cw + gap, c.top, cw, ch);
    r.fill_rounded_rect(r_ram, 14.0, surf);
    icons::draw_ram_icon(r, r_ram.left + 20.0, r_ram.top + 18.0, 12.0, dim);
    r.draw_text(
        ctx.i18n.t("system_ram"),
        rect(r_ram.left + 32.0, r_ram.top + 10.0, cw - 44.0, 16.0),
        TextStyle::Caption,
        dim,
        TextAlign::Left,
        true,
    );
    draw_metric_ticker(
        r,
        ctx,
        rect(r_ram.left + 14.0, r_ram.top + 28.0, cw - 28.0, 26.0),
        &ctx.anim.ram_ticker,
        &ram_txt,
        fg,
        alpha,
    );
    let ram_bar = rect(r_ram.left + 14.0, r_ram.bottom - 20.0, cw - 28.0, 7.0);
    r.fill_rounded_rect(ram_bar, 3.5, ctx.palette.surface_hover.mul_alpha(alpha));
    let ram_fill = (cw - 28.0) * (ram_pct_val / 100.0).clamp(0.0, 1.0);
    r.fill_rounded_rect(
        rect(ram_bar.left, ram_bar.top, ram_fill.max(6.0), 7.0),
        3.5,
        ctx.palette.success.with_alpha(alpha),
    );

    // 3. Download
    let r_dn = rect(c.left, c.top + ch + gap, cw, ch);
    r.fill_rounded_rect(r_dn, 14.0, surf);
    icons::draw_arrow_down(r, r_dn.left + 19.0, r_dn.top + 18.0, 11.0, ctx.palette.chart_down.with_alpha(alpha));
    r.draw_text(
        ctx.i18n.t("system_download"),
        rect(r_dn.left + 30.0, r_dn.top + 10.0, cw - 42.0, 16.0),
        TextStyle::Caption,
        dim,
        TextAlign::Left,
        true,
    );
    draw_metric_ticker(
        r,
        ctx,
        rect(r_dn.left + 14.0, r_dn.top + 28.0, cw - 28.0, 26.0),
        &ctx.anim.down_ticker,
        &down_txt,
        fg,
        alpha,
    );
    r.draw_sparkline(
        rect(r_dn.left + 14.0, r_dn.bottom - 30.0, cw - 28.0, 20.0),
        &ctx.system.down_history,
        64.0,
        ctx.palette.chart_down.with_alpha(alpha),
    );

    // 4. Upload
    let r_up = rect(c.left + cw + gap, c.top + ch + gap, cw, ch);
    r.fill_rounded_rect(r_up, 14.0, surf);
    icons::draw_arrow_up(r, r_up.left + 19.0, r_up.top + 18.0, 11.0, ctx.palette.chart_up.with_alpha(alpha));
    r.draw_text(
        ctx.i18n.t("system_upload"),
        rect(r_up.left + 30.0, r_up.top + 10.0, cw - 42.0, 16.0),
        TextStyle::Caption,
        dim,
        TextAlign::Left,
        true,
    );
    draw_metric_ticker(
        r,
        ctx,
        rect(r_up.left + 14.0, r_up.top + 28.0, cw - 28.0, 26.0),
        &ctx.anim.up_ticker,
        &up_txt,
        fg,
        alpha,
    );
    r.draw_sparkline(
        rect(r_up.left + 14.0, r_up.bottom - 30.0, cw - 28.0, 20.0),
        &ctx.system.up_history,
        64.0,
        ctx.palette.chart_up.with_alpha(alpha),
    );
}

fn render_tab_weather(r: &D2DRenderer, ctx: &ViewContext<'_>, c: D2D_RECT_F, alpha: f32) {
    let fg = ctx.palette.text_primary.with_alpha(alpha);
    let dim = ctx.palette.text_secondary.with_alpha(alpha);
    let surf = ctx.palette.surface.with_alpha(ctx.palette.surface.a * alpha);
    let accent = ctx.palette.accent.with_alpha(alpha);
    let w = c.right - c.left;

    if !ctx.weather.loaded {
        r.fill_rounded_rect(c, 14.0, surf);
        let msg = if ctx.weather.failed {
            ctx.i18n.t("weather_error")
        } else {
            ctx.i18n.t("weather_loading")
        };
        r.draw_text(msg, c, TextStyle::Subtitle, dim, TextAlign::Center, true);
        return;
    }

    // Top main weather card
    let top_h = 104.0;
    let main_card = rect(c.left, c.top, w, top_h);
    r.fill_rounded_rect(main_card, 14.0, surf);

    icons::draw_weather_icon(
        r,
        main_card.left + 50.0,
        main_card.top + 52.0,
        54.0,
        ctx.weather.condition,
        accent,
        dim,
    );

    r.draw_text(
        &ctx.weather.format_temp(ctx.weather.temp_c, ctx.cfg.temp_unit),
        rect(main_card.left + 96.0, main_card.top + 14.0, 110.0, 44.0),
        TextStyle::HeroClock,
        fg,
        TextAlign::Left,
        true,
    );
    r.draw_text(
        &format!(
            "{}  •  {}",
            ctx.weather.city,
            ctx.i18n.t(ctx.weather.condition.i18n_key())
        ),
        rect(main_card.left + 98.0, main_card.top + 64.0, 220.0, 22.0),
        TextStyle::BodyMedium,
        dim,
        TextAlign::Left,
        true,
    );

    // Right stats column inside weather card
    let rx = main_card.right - 180.0;
    let feels = format!(
        "{}: {}",
        ctx.i18n.t("weather_feels_like"),
        ctx.weather.format_temp(ctx.weather.feels_like_c, ctx.cfg.temp_unit)
    );
    let wind = format!("{}: {:.0} km/h", ctx.i18n.t("weather_wind"), ctx.weather.wind_kmh);
    let hum = format!("{}: {}%", ctx.i18n.t("weather_humidity"), ctx.weather.humidity);
    let hilo = format!(
        "Min {}  /  Max {}",
        ctx.weather.format_temp(ctx.weather.min_c, ctx.cfg.temp_unit),
        ctx.weather.format_temp(ctx.weather.max_c, ctx.cfg.temp_unit)
    );
    for (i, line) in [feels, wind, hum, hilo].iter().enumerate() {
        r.draw_text(
            line,
            rect(rx, main_card.top + 14.0 + i as f32 * 20.0, 166.0, 18.0),
            TextStyle::Caption,
            dim,
            TextAlign::Right,
            true,
        );
    }

    // Bottom 5-hour forecast strip
    let strip_y = main_card.bottom + 10.0;
    let strip_h = (c.bottom - strip_y).max(60.0);
    let count = ctx.weather.hourly.len().min(5);
    if count > 0 {
        let gap = 8.0;
        let cw = (w - gap * (count as f32 - 1.0)) / count as f32;
        for (i, pt) in ctx.weather.hourly.iter().take(count).enumerate() {
            let hr = rect(c.left + i as f32 * (cw + gap), strip_y, cw, strip_h);
            r.fill_rounded_rect(hr, 12.0, surf);
            r.draw_text(
                &pt.hour_label,
                rect(hr.left, hr.top + 6.0, cw, 16.0),
                TextStyle::Micro,
                dim,
                TextAlign::Center,
                true,
            );
            icons::draw_weather_icon(
                r,
                hr.left + cw * 0.5,
                hr.top + strip_h * 0.5,
                22.0,
                pt.condition,
                accent,
                dim,
            );
            r.draw_text(
                &ctx.weather.format_temp(pt.temp_c, ctx.cfg.temp_unit),
                rect(hr.left, hr.bottom - 22.0, cw, 18.0),
                TextStyle::BodyMedium,
                fg,
                TextAlign::Center,
                true,
            );
        }
    }
}

fn draw_app_badge(
    r: &D2DRenderer,
    badge_r: D2D_RECT_F,
    radius: f32,
    app_name: &str,
    fallback: crate::config::theme::Color,
    alpha: f32,
) {
    let lower = app_name.to_lowercase();
    let cx = (badge_r.left + badge_r.right) * 0.5;
    let cy = (badge_r.top + badge_r.bottom) * 0.5;
    let white = crate::config::theme::Color::from_rgba(255, 255, 255, alpha);

    if lower.contains("discord") {
        let dc_col = crate::config::theme::Color::from_rgb(88, 101, 242).with_alpha(alpha);
        r.fill_rounded_rect(badge_r, radius, dc_col);
        icons::draw_discord_logo(r, cx, cy, 17.0, white, dc_col);
        return;
    }
    if lower.contains("whatsapp") {
        let wp_col = crate::config::theme::Color::from_rgb(37, 211, 102).with_alpha(alpha);
        r.fill_rounded_rect(badge_r, radius, wp_col);
        icons::draw_whatsapp_logo(r, cx, cy, 17.0, white);
        return;
    }

    let (badge_ch, badge_col) = app_badge_style(app_name, fallback);
    r.fill_rounded_rect(badge_r, radius, badge_col.with_alpha(alpha * 0.22));
    r.draw_text(
        &badge_ch,
        badge_r,
        TextStyle::Subtitle,
        badge_col.with_alpha(alpha),
        TextAlign::Center,
        true,
    );
}

fn app_badge_style(
    app_name: &str,
    fallback: crate::config::theme::Color,
) -> (String, crate::config::theme::Color) {
    let lower = app_name.to_lowercase();
    if lower.contains("discord") {
        ("D".to_string(), crate::config::theme::Color::from_rgb(88, 101, 242))
    } else if lower.contains("whatsapp") {
        ("W".to_string(), crate::config::theme::Color::from_rgb(37, 211, 102))
    } else if lower.contains("telegram") {
        ("T".to_string(), crate::config::theme::Color::from_rgb(42, 171, 238))
    } else if lower.contains("slack") {
        ("S".to_string(), crate::config::theme::Color::from_rgb(224, 30, 90))
    } else if lower.contains("teams") {
        ("T".to_string(), crate::config::theme::Color::from_rgb(98, 100, 167))
    } else if lower.contains("mail") || lower.contains("outlook") {
        ("M".to_string(), crate::config::theme::Color::from_rgb(0, 120, 212))
    } else {
        let initial = app_name
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "N".to_string());
        (initial, fallback)
    }
}

fn render_tab_notifications(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    c: D2D_RECT_F,
    alpha: f32,
    hits: &mut Vec<HitBox>,
) {
    let fg = ctx.palette.text_primary.with_alpha(alpha);
    let dim = ctx.palette.text_secondary.with_alpha(alpha);
    let surf = ctx.palette.surface.with_alpha(ctx.palette.surface.a * alpha);
    let accent = ctx.palette.accent.with_alpha(alpha);
    let w = c.right - c.left;

    if ctx.notifications.restricted {
        r.fill_rounded_rect(c, 14.0, surf);
        r.draw_text(
            ctx.i18n.t("notif_permission_hint"),
            rect(c.left + 24.0, c.top + 48.0, w - 48.0, 44.0),
            TextStyle::CaptionWrap,
            fg,
            TextAlign::Center,
            true,
        );
        r.draw_text(
            "packaging\\enable-notifications.ps1",
            rect(c.left + 24.0, c.top + 98.0, w - 48.0, 22.0),
            TextStyle::Caption,
            accent,
            TextAlign::Center,
            true,
        );
        return;
    }

    if ctx.notifications.items.is_empty() {
        r.fill_rounded_rect(c, 14.0, surf);
        r.draw_text(
            ctx.i18n.t("notif_empty"),
            c,
            TextStyle::Body,
            dim,
            TextAlign::Center,
            true,
        );
        return;
    }

    // Header: Count + scroll indicator on left, Clear All on right
    let total = ctx.notifications.items.len();
    let max_scroll = total.saturating_sub(2);
    let start = ctx.notif_scroll.min(max_scroll);
    let header_txt = if total > 2 {
        format!(
            "{}  ({}–{} / {})",
            ctx.i18n.t("tab_notifications"),
            start + 1,
            (start + 2).min(total),
            total
        )
    } else {
        format!("{}  ({})", ctx.i18n.t("tab_notifications"), total)
    };
    r.draw_text(
        &header_txt,
        rect(c.left + 2.0, c.top, w - 120.0, 24.0),
        TextStyle::Caption,
        dim,
        TextAlign::Left,
        true,
    );

    let clear_r = rect(c.right - 108.0, c.top, 108.0, 24.0);
    draw_text_btn(r, ctx, clear_r, ctx.i18n.t("notif_clear_all"), false, alpha);
    hits.push(HitBox {
        rect: clear_r,
        action: UiAction::NotificationsClear,
    });

    // Detailed 2-line wrapped notification cards (Discord, WhatsApp, etc.)
    let mut y = c.top + 32.0;
    let card_h = 78.0;
    for item in ctx.notifications.items.iter().skip(start).take(2) {
        if y + card_h > c.bottom + 2.0 {
            break;
        }
        let rr = rect(c.left, y, w, card_h);
        r.fill_rounded_rect(rr, 12.0, surf);

        // App-colored badge (real vector logo for Discord & WhatsApp)
        let badge_r = rect(rr.left + 12.0, rr.top + 12.0, 28.0, 28.0);
        draw_app_badge(r, badge_r, 8.0, &item.app_name, accent, alpha);

        let tx = badge_r.right + 10.0;
        let dismiss_r = rect(rr.right - 30.0, rr.top + 8.0, 22.0, 22.0);
        let meta_w = 128.0;
        let title_w = (dismiss_r.left - tx - meta_w - 6.0).max(80.0);

        let headline = if item.title.is_empty() {
            item.app_name.as_str()
        } else {
            item.title.as_str()
        };
        r.draw_text(
            headline,
            rect(tx, rr.top + 9.0, title_w, 20.0),
            TextStyle::BodyMedium,
            fg,
            TextAlign::Left,
            true,
        );
        r.draw_text(
            &format!("{}  •  {}", item.app_name, item.time_label),
            rect(dismiss_r.left - meta_w - 4.0, rr.top + 10.0, meta_w, 18.0),
            TextStyle::Micro,
            dim,
            TextAlign::Right,
            true,
        );

        // Per-item dismiss button (×)
        let dis_hov = is_hovered(ctx.hover_pos, dismiss_r);
        if dis_hov {
            r.fill_circle(
                (dismiss_r.left + dismiss_r.right) * 0.5,
                (dismiss_r.top + dismiss_r.bottom) * 0.5,
                10.0,
                ctx.palette.surface_hover.mul_alpha(alpha),
            );
        }
        r.draw_text(
            "×",
            dismiss_r,
            TextStyle::Body,
            if dis_hov { fg } else { dim },
            TextAlign::Center,
            true,
        );
        hits.push(HitBox {
            rect: dismiss_r,
            action: UiAction::NotificationDismiss(item.id),
        });

        // Wrapped multi-line message body (up to 2 full lines!)
        if !item.body.is_empty() {
            r.draw_text(
                &item.body,
                rect(tx, rr.top + 32.0, rr.right - tx - 14.0, 38.0),
                TextStyle::CaptionWrap,
                dim,
                TextAlign::Left,
                false,
            );
        }

        y += card_h + 8.0;
    }
}

fn render_tab_screenshot(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    c: D2D_RECT_F,
    alpha: f32,
    hits: &mut Vec<HitBox>,
) {
    let fg = ctx.palette.text_primary.with_alpha(alpha);
    let dim = ctx.palette.text_secondary.with_alpha(alpha);
    let surf = ctx.palette.surface.with_alpha(ctx.palette.surface.a * alpha);
    let accent = ctx.palette.accent.with_alpha(alpha);
    let border = ctx.palette.border.with_alpha(ctx.palette.border.a * alpha);
    let w = c.right - c.left;
    let h = c.bottom - c.top;

    // Left Column (56%): Live Screenshot Preview Card
    let gap = 14.0;
    let left_w = (w - gap) * 0.56;
    let right_w = w - gap - left_w;
    let preview_card = rect(c.left, c.top, left_w, h);
    let prev_hov = is_hovered(ctx.hover_pos, preview_card);
    r.fill_rounded_rect(preview_card, 14.0, surf);
    r.stroke_rounded_rect(
        preview_card,
        14.0,
        1.0,
        if prev_hov && ctx.screenshot_last.is_some() {
            accent.with_alpha(alpha * 0.65)
        } else {
            border
        },
    );

    if let Some(last) = ctx.screenshot_last {
        let img_pad = 8.0;
        let footer_h = 34.0;
        let img_box = rect(
            preview_card.left + img_pad,
            preview_card.top + img_pad,
            left_w - img_pad * 2.0,
            (h - img_pad * 2.0 - footer_h).max(40.0),
        );
        r.fill_rounded_rect(
            img_box,
            9.0,
            ctx.palette.background.with_alpha(alpha * 0.85),
        );
        if let Some(bmp) = ctx.screenshot_preview {
            r.draw_bitmap_contain(bmp, img_box, alpha);
        }

        // Preview footer: resolution + status
        let fy = preview_card.bottom - footer_h;
        let res_txt = format!("{} × {}  •  {}", last.image.width, last.image.height, last.timestamp);
        r.draw_text(
            &res_txt,
            rect(preview_card.left + 12.0, fy + 2.0, left_w - 24.0, 14.0),
            TextStyle::Micro,
            fg,
            TextAlign::Left,
            true,
        );
        let status_txt = if ctx.screenshot_copied_flash {
            ctx.i18n.t("ss_copied")
        } else if last.copied {
            ctx.i18n.t("ss_saved_copied")
        } else {
            ctx.i18n.t("ss_saved_only")
        };
        r.draw_text(
            status_txt,
            rect(preview_card.left + 12.0, fy + 16.0, left_w - 24.0, 14.0),
            TextStyle::Micro,
            ctx.palette.success.with_alpha(alpha),
            TextAlign::Left,
            true,
        );

        if last.saved_path.is_some() {
            hits.push(HitBox {
                rect: preview_card,
                action: UiAction::ScreenshotOpenFile,
            });
        }
    } else {
        r.draw_text(
            ctx.i18n.t("ss_empty_title"),
            rect(preview_card.left + 16.0, c.top + h * 0.5 - 20.0, left_w - 32.0, 20.0),
            TextStyle::BodyMedium,
            fg,
            TextAlign::Center,
            true,
        );
        r.draw_text(
            ctx.i18n.t("ss_empty_sub"),
            rect(preview_card.left + 16.0, c.top + h * 0.5 + 2.0, left_w - 32.0, 18.0),
            TextStyle::Micro,
            dim,
            TextAlign::Center,
            true,
        );
    }

    // Right Column (44%): Capture Controls
    let rx = c.left + left_w + gap;
    let mut ry = c.top;

    // 1. Primary Capture Buttons: Full Screen & Select Region (with crisp icons)
    let btn_gap = 8.0;
    let half_w = (right_w - btn_gap) * 0.5;
    let full_r = rect(rx, ry, half_w, 38.0);
    let reg_r = rect(rx + half_w + btn_gap, ry, half_w, 38.0);
    draw_icon_text_btn(r, ctx, full_r, ctx.i18n.t("ss_fullscreen"), true, alpha, |r, cx, cy, col| {
        icons::draw_monitor_icon(r, cx, cy, 13.0, col);
    });
    draw_icon_text_btn(r, ctx, reg_r, ctx.i18n.t("ss_region"), true, alpha, |r, cx, cy, col| {
        icons::draw_crop_icon(r, cx, cy, 13.0, col);
    });
    hits.push(HitBox {
        rect: full_r,
        action: UiAction::ScreenshotFull,
    });
    hits.push(HitBox {
        rect: reg_r,
        action: UiAction::ScreenshotRegion,
    });
    ry += 48.0;

    // 2. Delay Selector (0s / 3s / 5s)
    let delays: [(&str, u32); 3] = [
        (ctx.i18n.t("ss_delay_now"), 0),
        ("3s", 3),
        ("5s", 5),
    ];
    let seg_r = rect(rx, ry, right_w, 30.0);
    r.fill_rounded_rect(seg_r, 9.0, surf);
    r.stroke_rounded_rect(seg_r, 9.0, 1.0, border);
    let seg_w = (right_w - 6.0) / 3.0;
    for (i, (lbl, secs)) in delays.iter().enumerate() {
        let ir = rect(rx + 3.0 + i as f32 * seg_w, ry + 3.0, seg_w, 24.0);
        let active = ctx.cfg.screenshot_delay_secs == *secs;
        let hov = is_hovered(ctx.hover_pos, ir);
        if active {
            r.fill_rounded_rect(ir, 6.5, accent);
        } else if hov {
            r.fill_rounded_rect(ir, 6.5, ctx.palette.surface_hover.mul_alpha(alpha));
        }
        r.draw_text(
            lbl,
            ir,
            TextStyle::Caption,
            if active {
                ctx.palette.accent_text.with_alpha(alpha)
            } else if hov {
                fg
            } else {
                dim
            },
            TextAlign::Center,
            true,
        );
        hits.push(HitBox {
            rect: ir,
            action: UiAction::ScreenshotSetDelay(*secs),
        });
    }
    ry += 40.0;

    // 3. Copy & Open Folder Buttons
    let copy_r = rect(rx, ry, half_w, 32.0);
    let folder_r = rect(rx + half_w + btn_gap, ry, half_w, 32.0);
    let copy_lbl = if ctx.screenshot_copied_flash {
        ctx.i18n.t("ss_copied")
    } else {
        ctx.i18n.t("ss_copy")
    };
    draw_icon_text_btn(
        r,
        ctx,
        copy_r,
        copy_lbl,
        ctx.screenshot_copied_flash,
        if ctx.screenshot_last.is_some() { alpha } else { alpha * 0.45 },
        |r, cx, cy, col| icons::draw_copy_icon(r, cx, cy, 12.0, col),
    );
    draw_icon_text_btn(
        r,
        ctx,
        folder_r,
        ctx.i18n.t("ss_open_folder"),
        false,
        alpha,
        |r, cx, cy, col| icons::draw_folder_icon(r, cx, cy, 12.0, col),
    );
    if ctx.screenshot_last.is_some() {
        hits.push(HitBox {
            rect: copy_r,
            action: UiAction::ScreenshotCopy,
        });
    }
    hits.push(HitBox {
        rect: folder_r,
        action: UiAction::ScreenshotOpenFolder,
    });
    ry += 42.0;

    // 4. Auto-Copy Toggle Bar
    let ac_r = rect(rx, ry, right_w, 30.0);
    let ac_hov = is_hovered(ctx.hover_pos, ac_r);
    r.fill_rounded_rect(
        ac_r,
        9.0,
        if ac_hov {
            ctx.palette.surface_hover.mul_alpha(alpha)
        } else {
            surf
        },
    );
    r.stroke_rounded_rect(ac_r, 9.0, 1.0, border);
    r.draw_text(
        ctx.i18n.t("ss_auto_copy"),
        rect(ac_r.left + 12.0, ac_r.top, right_w - 56.0, 30.0),
        TextStyle::Caption,
        fg,
        TextAlign::Left,
        true,
    );
    let dot_col = if ctx.cfg.screenshot_auto_copy {
        ctx.palette.success.with_alpha(alpha)
    } else {
        dim.with_alpha(alpha * 0.4)
    };
    let pill_r = rect(ac_r.right - 36.0, ac_r.top + 7.0, 26.0, 16.0);
    r.fill_rounded_rect(pill_r, 8.0, dot_col);
    let knob_x = if ctx.cfg.screenshot_auto_copy {
        pill_r.right - 8.0
    } else {
        pill_r.left + 8.0
    };
    r.fill_circle(knob_x, pill_r.top + 8.0, 5.5, fg);
    hits.push(HitBox {
        rect: ac_r,
        action: UiAction::ScreenshotToggleAutoCopy,
    });
}

fn render_tab_plugins(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    c: D2D_RECT_F,
    alpha: f32,
    hits: &mut Vec<HitBox>,
) {
    let fg = ctx.palette.text_primary.with_alpha(alpha);
    let dim = ctx.palette.text_secondary.with_alpha(alpha);
    let surf = ctx.palette.surface.with_alpha(ctx.palette.surface.a * alpha);
    let accent = ctx.palette.accent.with_alpha(alpha);
    let w = c.right - c.left;

    // Full-width single-row plugin dock + sleek 26x26 refresh icon on far right
    let reload_size = 26.0;
    let reload_r = rect(c.right - reload_size, c.top, reload_size, reload_size);
    let reload_hov = is_hovered(ctx.hover_pos, reload_r);
    r.fill_rounded_rect(
        reload_r,
        8.0,
        if reload_hov {
            ctx.palette.surface_hover.with_alpha(ctx.palette.surface_hover.a * alpha)
        } else {
            surf
        },
    );
    r.stroke_rounded_rect(
        reload_r,
        8.0,
        1.0,
        ctx.palette.border.with_alpha(ctx.palette.border.a * alpha),
    );
    icons::draw_refresh(
        r,
        reload_r.left + reload_size * 0.5,
        reload_r.top + reload_size * 0.5,
        13.0,
        if reload_hov { fg } else { dim },
    );
    hits.push(HitBox { rect: reload_r, action: UiAction::PluginReload });

    let enabled = ctx.plugins.enabled_plugins();
    if enabled.is_empty() {
        let card = rect(c.left, c.top + 36.0, w, c.bottom - c.top - 36.0);
        r.fill_rounded_rect(card, 14.0, surf);
        r.draw_text(
            ctx.i18n.t("plugins_empty"),
            card,
            TextStyle::Body,
            dim,
            TextAlign::Center,
            true,
        );
        return;
    }

    let short_plugin_label = |id: &str, name: &str| -> String {
        match id {
            "battery-devices" => "Pil".to_string(),
            "match-fixtures" => "Maç".to_string(),
            "audio-mixer" => "Ses".to_string(),
            "clipboard-history" => "Pano".to_string(),
            "net-ping" => "Ping".to_string(),
            "market-ticker" => "Piyasa".to_string(),
            "steam-tracker" => "Steam".to_string(),
            "quick-timer" => "Sayaç".to_string(),
            "quick-translate" => "Çeviri".to_string(),
            "color-picker" => "Renk".to_string(),
            _ => name.chars().take(8).collect(),
        }
    };

    let dock_w = (reload_r.left - c.left - 6.0).max(120.0);
    let dock_r = rect(c.left, c.top, dock_w, 26.0);
    r.fill_rounded_rect(dock_r, 9.0, surf);
    r.stroke_rounded_rect(
        dock_r,
        9.0,
        1.0,
        ctx.palette.border.with_alpha(ctx.palette.border.a * alpha),
    );

    let max_visible = 7usize;
    let needs_pager = enabled.len() > max_visible;
    let active_pos = enabled
        .iter()
        .position(|(idx, _)| *idx == ctx.plugins.active_index)
        .unwrap_or(0);

    let (strip_left, strip_w, start_pos, visible_count) = if needs_pager {
        let prev_r = rect(dock_r.left + 2.0, dock_r.top + 2.0, 20.0, 22.0);
        let next_r = rect(dock_r.right - 22.0, dock_r.top + 2.0, 20.0, 22.0);
        r.draw_text("‹", prev_r, TextStyle::BodyMedium, dim, TextAlign::Center, true);
        r.draw_text("›", next_r, TextStyle::BodyMedium, dim, TextAlign::Center, true);
        hits.push(HitBox { rect: prev_r, action: UiAction::PluginStep(-1) });
        hits.push(HitBox { rect: next_r, action: UiAction::PluginStep(1) });
        let sp = active_pos.saturating_sub(max_visible - 1);
        (prev_r.right + 2.0, next_r.left - prev_r.right - 4.0, sp, max_visible)
    } else {
        (dock_r.left + 2.0, dock_w - 4.0, 0, enabled.len())
    };

    let seg_gap = 2.0;
    let seg_w = ((strip_w - seg_gap * (visible_count.saturating_sub(1) as f32)) / visible_count.max(1) as f32).max(46.0);
    let accent_lum = 0.299 * accent.r + 0.587 * accent.g + 0.114 * accent.b;
    let on_accent = if accent_lum > 0.58 {
        crate::config::theme::Color::from_rgb(16, 18, 22).with_alpha(alpha)
    } else {
        crate::config::theme::Color::from_rgb(255, 255, 255).with_alpha(alpha)
    };

    for (vis_i, (idx, plugin)) in enabled.iter().skip(start_pos).take(visible_count).enumerate() {
        let sx = strip_left + vis_i as f32 * (seg_w + seg_gap);
        let sr = rect(sx, dock_r.top + 2.0, seg_w, 22.0);
        let active = *idx == ctx.plugins.active_index;
        let hov = is_hovered(ctx.hover_pos, sr);

        if active {
            r.fill_rounded_rect(sr, 7.0, accent);
        } else if hov {
            r.fill_rounded_rect(
                sr,
                7.0,
                ctx.palette.surface_hover.with_alpha(ctx.palette.surface_hover.a * alpha),
            );
        }

        let item_col = if active {
            on_accent
        } else if hov {
            fg
        } else {
            dim
        };

        let label = short_plugin_label(&plugin.manifest.id, &plugin.manifest.name);
        let icon_x = sr.left + 11.0;
        let icon_y = sr.top + 11.0;
        icons::draw_plugin_icon(r, &plugin.manifest.id, icon_x, icon_y, 11.0, item_col);
        r.draw_text(
            &label,
            rect(sr.left + 19.0, sr.top, (seg_w - 22.0).max(20.0), 22.0),
            TextStyle::Micro,
            item_col,
            TextAlign::Center,
            true,
        );
        hits.push(HitBox {
            rect: sr,
            action: UiAction::PluginSelect(*idx),
        });
    }

    // Active Plugin Card
    let active_plugin = enabled
        .iter()
        .find(|(idx, _)| *idx == ctx.plugins.active_index)
        .or_else(|| enabled.first())
        .map(|(_, p)| *p);

    if let Some(plugin) = active_plugin {
        let area = rect(c.left, c.top + 36.0, w, (c.bottom - c.top - 36.0).max(80.0));
        let is_card_grid = plugin
            .tree
            .nodes
            .iter()
            .any(|n| matches!(n, PluginNode::DeviceCards(_)));

        if is_card_grid {
            if let Some(PluginNode::DeviceCards(cards)) = plugin
                .tree
                .nodes
                .iter()
                .find(|n| matches!(n, PluginNode::DeviceCards(_)))
            {
                let count = cards.len().max(1) as f32;
                let gap = 10.0;
                let card_w = (w - gap * (count - 1.0)) / count;
                let card_h = area.bottom - area.top;

                for (i, dc) in cards.iter().enumerate() {
                    let cx = area.left + i as f32 * (card_w + gap);
                    let cr = rect(cx, area.top, card_w, card_h);
                    let hovered = is_hovered(ctx.hover_pos, cr);

                    let tone_col = match dc.tone.as_str() {
                        "good" => ctx.palette.success.with_alpha(alpha),
                        "warn" => ctx.palette.warning.with_alpha(alpha),
                        "danger" => ctx.palette.danger.with_alpha(alpha),
                        "muted" => dim.with_alpha(alpha * 0.55),
                        _ => accent,
                    };

                    r.fill_rounded_rect(
                        cr,
                        14.0,
                        if hovered {
                            ctx.palette.surface_hover.mul_alpha(alpha)
                        } else {
                            surf
                        },
                    );
                    r.stroke_rounded_rect(
                        cr,
                        14.0,
                        1.0,
                        if dc.dimmed {
                            ctx.palette.border.with_alpha(ctx.palette.border.a * alpha * 0.7)
                        } else {
                            tone_col.with_alpha(alpha * 0.28)
                        },
                    );

                    // Top status pill (connection / sleeping / charging)
                    let status_r = rect(cx + 10.0, cr.top + 9.0, card_w - 20.0, 14.0);
                    r.draw_text(
                        &dc.status_text,
                        status_r,
                        TextStyle::Micro,
                        if dc.dimmed { dim } else { tone_col },
                        TextAlign::Center,
                        true,
                    );

                    // Product PNG logo centered
                    let bmp = match dc.icon.as_str() {
                        "mouse" => ctx.device_icons.mouse.as_ref(),
                        "headset" => ctx.device_icons.headset.as_ref(),
                        "keyboard" => ctx.device_icons.keyboard.as_ref(),
                        _ => None,
                    };
                    let img_h = (card_h - 92.0).clamp(42.0, 68.0);
                    let img_r = rect(cx + 16.0, cr.top + 26.0, card_w - 32.0, img_h);
                    if let Some(b) = bmp {
                        let img_alpha = if dc.dimmed { alpha * 0.42 } else { alpha };
                        r.draw_bitmap_contain(b, img_r, img_alpha);
                    }

                    // Bold battery percentage / status figure
                    let val_y = cr.bottom - 56.0;
                    r.draw_text(
                        &dc.value,
                        rect(cx + 8.0, val_y, card_w - 16.0, 26.0),
                        TextStyle::MetricValue,
                        if dc.dimmed { dim } else { tone_col },
                        TextAlign::Center,
                        true,
                    );

                    // Short device name
                    r.draw_text(
                        &dc.name,
                        rect(cx + 8.0, cr.bottom - 30.0, card_w - 16.0, 14.0),
                        TextStyle::Micro,
                        if dc.dimmed { dim } else { fg },
                        TextAlign::Center,
                        true,
                    );

                    // Sleek 4px battery fill bar along bottom of card
                    let bar_r = rect(cx + 14.0, cr.bottom - 12.0, card_w - 28.0, 4.0);
                    r.fill_rounded_rect(
                        bar_r,
                        2.0,
                        ctx.palette.surface_hover.mul_alpha(alpha),
                    );
                    if let Some(p) = dc.progress {
                        if p > 0.01 {
                            r.fill_rounded_rect(
                                rect(bar_r.left, bar_r.top, ((bar_r.right - bar_r.left) * p).max(5.0), 4.0),
                                2.0,
                                tone_col,
                            );
                        }
                    }

                    // Clicking any card triggers instant refresh
                    hits.push(HitBox {
                        rect: cr,
                        action: UiAction::PluginAction {
                            plugin_id: plugin.manifest.id.clone(),
                            action_id: "refresh".to_string(),
                        },
                    });
                }
            }
            return;
        }

        if let Some(PluginNode::MatchCards {
            filters,
            items,
            page_label,
            can_prev,
            can_next,
            empty_text,
        }) = plugin
            .tree
            .nodes
            .iter()
            .find(|n| matches!(n, PluginNode::MatchCards { .. }))
        {
            // Top bar: league filter chips (left) + pagination counter & prev/next (right)
            let bar_h = 22.0;
            let nav_btn_w = 22.0;
            let next_r = rect(area.right - nav_btn_w, area.top, nav_btn_w, bar_h);
            let prev_r = rect(next_r.left - 4.0 - nav_btn_w, area.top, nav_btn_w, bar_h);

            // Prev / Next arrow buttons
            let draw_nav = |btn_r: D2D_RECT_F, enabled: bool, glyph: &str, action_id: &str, hits: &mut Vec<HitBox>| {
                let hovered = enabled && is_hovered(ctx.hover_pos, btn_r);
                let bg = if hovered {
                    ctx.palette.surface_hover.with_alpha(ctx.palette.surface_hover.a * alpha)
                } else {
                    surf
                };
                r.fill_rounded_rect(btn_r, 7.0, bg);
                r.stroke_rounded_rect(
                    btn_r,
                    7.0,
                    1.0,
                    ctx.palette.border.with_alpha(ctx.palette.border.a * alpha),
                );
                r.draw_text(
                    glyph,
                    btn_r,
                    TextStyle::BodyMedium,
                    if enabled { fg } else { dim.with_alpha(alpha * 0.35) },
                    TextAlign::Center,
                    true,
                );
                if enabled {
                    hits.push(HitBox {
                        rect: btn_r,
                        action: UiAction::PluginAction {
                            plugin_id: plugin.manifest.id.clone(),
                            action_id: action_id.to_string(),
                        },
                    });
                }
            };
            draw_nav(prev_r, *can_prev, "▲", "prev", hits);
            draw_nav(next_r, *can_next, "▼", "next", hits);

            if !page_label.is_empty() {
                let lbl_r = rect(prev_r.left - 62.0, area.top, 56.0, bar_h);
                r.draw_text(
                    page_label,
                    lbl_r,
                    TextStyle::Micro,
                    dim,
                    TextAlign::Right,
                    true,
                );
            }

            // League filter chips
            let mut fx = area.left;
            let max_fx = prev_r.left - 66.0;
            for chip in filters {
                let cw = (chip.label.chars().count() as f32 * 6.5 + 18.0).clamp(44.0, 88.0);
                if fx + cw > max_fx {
                    break;
                }
                let fr = rect(fx, area.top, cw, bar_h);
                let hovered = is_hovered(ctx.hover_pos, fr);
                if chip.active {
                    r.fill_rounded_rect(fr, 11.0, accent);
                    let lum = 0.299 * accent.r + 0.587 * accent.g + 0.114 * accent.b;
                    let on_accent = if lum > 0.58 {
                        crate::config::theme::Color::from_rgb(16, 18, 22).with_alpha(alpha)
                    } else {
                        crate::config::theme::Color::from_rgb(255, 255, 255).with_alpha(alpha)
                    };
                    r.draw_text(&chip.label, fr, TextStyle::Micro, on_accent, TextAlign::Center, true);
                } else {
                    r.fill_rounded_rect(
                        fr,
                        11.0,
                        if hovered {
                            ctx.palette.surface_hover.with_alpha(ctx.palette.surface_hover.a * alpha)
                        } else {
                            surf
                        },
                    );
                    r.stroke_rounded_rect(
                        fr,
                        11.0,
                        1.0,
                        ctx.palette.border.with_alpha(ctx.palette.border.a * alpha),
                    );
                    r.draw_text(
                        &chip.label,
                        fr,
                        TextStyle::Micro,
                        if hovered { fg } else { dim },
                        TextAlign::Center,
                        true,
                    );
                }
                hits.push(HitBox {
                    rect: fr,
                    action: UiAction::PluginAction {
                        plugin_id: plugin.manifest.id.clone(),
                        action_id: chip.id.clone(),
                    },
                });
                fx += cw + 5.0;
            }

            // Cards area below filter bar
            let cards_top = area.top + bar_h + 8.0;
            let cards_h = (area.bottom - cards_top).max(96.0);

            if items.is_empty() {
                let empty_r = rect(area.left, cards_top, w, cards_h);
                r.fill_rounded_rect(empty_r, 14.0, surf);
                r.stroke_rounded_rect(
                    empty_r,
                    14.0,
                    1.0,
                    ctx.palette.border.with_alpha(ctx.palette.border.a * alpha),
                );
                let msg = if empty_text.is_empty() {
                    "Önümüzdeki 7 günde maç bulunamadı."
                } else {
                    empty_text.as_str()
                };
                r.draw_text(msg, empty_r, TextStyle::Body, dim, TextAlign::Center, true);
                return;
            }

            let gap = 6.0;
            let row_count = 3usize;
            let card_h = ((cards_h - gap * (row_count as f32 - 1.0)) / row_count as f32).max(34.0);

            for (i, mc) in items.iter().take(row_count).enumerate() {
                let cy = cards_top + i as f32 * (card_h + gap);
                let cr = rect(area.left, cy, w, card_h);
                let hovered = is_hovered(ctx.hover_pos, cr);
                let is_live = mc.state == "in";
                let is_post = mc.state == "post";

                r.fill_rounded_rect(
                    cr,
                    11.0,
                    if hovered {
                        ctx.palette.surface_hover.with_alpha(ctx.palette.surface_hover.a * alpha)
                    } else {
                        surf
                    },
                );
                r.stroke_rounded_rect(
                    cr,
                    11.0,
                    1.0,
                    if is_live {
                        ctx.palette.danger.with_alpha(alpha * 0.45)
                    } else {
                        ctx.palette.border.with_alpha(ctx.palette.border.a * alpha)
                    },
                );

                // Left: League label
                r.draw_text(
                    &mc.league,
                    rect(cr.left + 11.0, cr.top, 60.0, card_h),
                    TextStyle::Micro,
                    dim,
                    TextAlign::Left,
                    true,
                );

                // Split time_label into date part & HH:MM part
                let (date_part, hhmm_part) = if let Some((d, t)) = mc.time_label.split_once(" · ") {
                    (d.trim(), t.trim())
                } else if let Some((d, t)) = mc.time_label.rsplit_once(' ') {
                    (d.trim(), t.trim())
                } else {
                    ("", mc.time_label.as_str())
                };

                // Center pill: score (if live/post) or kickoff HH:MM (if pre)
                let mid_x = cr.left + w * 0.51;
                let pill_w = 52.0;
                let pill_h = 22.0;
                let pill_r = rect(
                    mid_x - pill_w * 0.5,
                    cr.top + (card_h - pill_h) * 0.5,
                    pill_w,
                    pill_h,
                );

                let center_text = if is_live || is_post {
                    format!("{} - {}", mc.home_score, mc.away_score)
                } else {
                    hhmm_part.to_string()
                };
                let pill_bg = if is_live {
                    ctx.palette.danger.with_alpha(0.16 * alpha)
                } else {
                    ctx.palette.surface_hover.with_alpha(ctx.palette.surface_hover.a * alpha * 0.9)
                };
                let center_fg = if is_live {
                    ctx.palette.danger.with_alpha(alpha)
                } else if !is_post && date_part == "Bugün" {
                    accent
                } else {
                    fg
                };
                r.fill_rounded_rect(pill_r, 7.0, pill_bg);
                r.draw_text(
                    &center_text,
                    pill_r,
                    TextStyle::Caption,
                    center_fg,
                    TextAlign::Center,
                    true,
                );

                // Helper to draw real club logo PNG (falls back to colored abbr badge while loading)
                let badge_sz = 24.0;
                let badge_y = cr.top + (card_h - badge_sz) * 0.5;
                let draw_crest = |bx: f32, logo_url: &str, abbr: &str, hex: &str| {
                    let br = rect(bx, badge_y, badge_sz, badge_sz);
                    if !logo_url.is_empty() {
                        if let Some(bmp) = ctx.team_logos.get(logo_url) {
                            r.draw_bitmap_contain(bmp, br, alpha);
                            return;
                        }
                    }
                    let col = crate::config::theme::Color::from_hex(hex)
                        .unwrap_or(ctx.palette.accent)
                        .with_alpha(alpha);
                    r.fill_rounded_rect(br, 6.0, col);
                    r.stroke_rounded_rect(
                        br,
                        6.0,
                        1.0,
                        crate::config::theme::Color::from_rgb(255, 255, 255)
                            .with_alpha(0.16 * alpha),
                    );
                    let lum = 0.299 * col.r + 0.587 * col.g + 0.114 * col.b;
                    let ink = if lum > 0.60 {
                        crate::config::theme::Color::from_rgb(16, 18, 22).with_alpha(alpha)
                    } else {
                        crate::config::theme::Color::from_rgb(255, 255, 255).with_alpha(alpha)
                    };
                    let short: String = abbr.chars().take(3).collect();
                    r.draw_text(&short, br, TextStyle::Micro, ink, TextAlign::Center, true);
                };

                let home_badge_x = pill_r.left - 8.0 - badge_sz;
                let away_badge_x = pill_r.right + 8.0;
                draw_crest(home_badge_x, &mc.home_logo, &mc.home_abbr, &mc.home_color);
                draw_crest(away_badge_x, &mc.away_logo, &mc.away_abbr, &mc.away_color);

                // Home team name (right-aligned to home crest)
                let home_left = cr.left + 72.0;
                let home_w = (home_badge_x - 7.0 - home_left).max(40.0);
                r.draw_text(
                    &mc.home_name,
                    rect(home_left, cr.top, home_w, card_h),
                    TextStyle::BodyMedium,
                    fg,
                    TextAlign::Right,
                    true,
                );

                // Away team name (left-aligned from away crest)
                let away_left = away_badge_x + badge_sz + 7.0;
                let right_meta_w = 64.0;
                let away_w = (cr.right - 10.0 - right_meta_w - away_left).max(40.0);
                r.draw_text(
                    &mc.away_name,
                    rect(away_left, cr.top, away_w, card_h),
                    TextStyle::BodyMedium,
                    fg,
                    TextAlign::Left,
                    true,
                );

                // Far right: Date or Live/FT indicator
                let meta_r = rect(cr.right - 10.0 - right_meta_w, cr.top, right_meta_w, card_h);
                if is_live {
                    let live_col = ctx.palette.danger.with_alpha(alpha);
                    let live_txt = if mc.status_detail.is_empty() {
                        "CANLI".to_string()
                    } else {
                        mc.status_detail.clone()
                    };
                    let txt_w = (live_txt.chars().count() as f32 * 6.0 + 4.0).min(right_meta_w - 10.0);
                    r.fill_circle(meta_r.right - txt_w - 6.0, cr.top + card_h * 0.5, 2.8, live_col);
                    r.draw_text(&live_txt, meta_r, TextStyle::Micro, live_col, TextAlign::Right, true);
                } else if is_post {
                    r.draw_text("MS", meta_r, TextStyle::Micro, dim, TextAlign::Right, true);
                } else {
                    let date_col = if date_part == "Bugün" { accent } else { dim };
                    r.draw_text(date_part, meta_r, TextStyle::Micro, date_col, TextAlign::Right, true);
                }
            }
            return;
        }

        // Generic 3-row stacked ListCards (Clipboard, Markets, Steam)
        if let Some(PluginNode::ListCards {
            filters,
            items,
            page_label,
            can_prev,
            can_next,
            empty_text,
        }) = plugin
            .tree
            .nodes
            .iter()
            .find(|n| matches!(n, PluginNode::ListCards { .. }))
        {
            let has_bar = !filters.is_empty() || !page_label.is_empty() || *can_prev || *can_next;
            let bar_h = if has_bar { 22.0 } else { 0.0 };

            if has_bar {
                let nav_btn_w = 22.0;
                let next_r = rect(area.right - nav_btn_w, area.top, nav_btn_w, bar_h);
                let prev_r = rect(next_r.left - 4.0 - nav_btn_w, area.top, nav_btn_w, bar_h);

                if *can_prev || *can_next {
                    for (btn_r, en, glyph, act) in [
                        (prev_r, *can_prev, "▲", "prev"),
                        (next_r, *can_next, "▼", "next"),
                    ] {
                        let hov = en && is_hovered(ctx.hover_pos, btn_r);
                        r.fill_rounded_rect(
                            btn_r,
                            7.0,
                            if hov {
                                ctx.palette.surface_hover.with_alpha(ctx.palette.surface_hover.a * alpha)
                            } else {
                                surf
                            },
                        );
                        r.stroke_rounded_rect(
                            btn_r,
                            7.0,
                            1.0,
                            ctx.palette.border.with_alpha(ctx.palette.border.a * alpha),
                        );
                        r.draw_text(
                            glyph,
                            btn_r,
                            TextStyle::BodyMedium,
                            if en { fg } else { dim.with_alpha(alpha * 0.35) },
                            TextAlign::Center,
                            true,
                        );
                        if en {
                            hits.push(HitBox {
                                rect: btn_r,
                                action: UiAction::PluginAction {
                                    plugin_id: plugin.manifest.id.clone(),
                                    action_id: act.to_string(),
                                },
                            });
                        }
                    }
                }

                if !page_label.is_empty() {
                    let lbl_right = if *can_prev || *can_next {
                        prev_r.left - 6.0
                    } else {
                        area.right
                    };
                    r.draw_text(
                        page_label,
                        rect(lbl_right - 60.0, area.top, 60.0, bar_h),
                        TextStyle::Micro,
                        dim,
                        TextAlign::Right,
                        true,
                    );
                }

                let mut fx = area.left;
                let max_fx = prev_r.left - 66.0;
                for chip in filters {
                    let cw = (chip.label.chars().count() as f32 * 6.5 + 18.0).clamp(48.0, 96.0);
                    if fx + cw > max_fx {
                        break;
                    }
                    let fr = rect(fx, area.top, cw, bar_h);
                    let hov = is_hovered(ctx.hover_pos, fr);
                    if chip.active {
                        r.fill_rounded_rect(fr, 11.0, accent);
                        let lum = 0.299 * accent.r + 0.587 * accent.g + 0.114 * accent.b;
                        let on_acc = if lum > 0.58 {
                            crate::config::theme::Color::from_rgb(16, 18, 22).with_alpha(alpha)
                        } else {
                            crate::config::theme::Color::from_rgb(255, 255, 255).with_alpha(alpha)
                        };
                        r.draw_text(&chip.label, fr, TextStyle::Micro, on_acc, TextAlign::Center, true);
                    } else {
                        r.fill_rounded_rect(
                            fr,
                            11.0,
                            if hov {
                                ctx.palette.surface_hover.with_alpha(ctx.palette.surface_hover.a * alpha)
                            } else {
                                surf
                            },
                        );
                        r.stroke_rounded_rect(
                            fr,
                            11.0,
                            1.0,
                            ctx.palette.border.with_alpha(ctx.palette.border.a * alpha),
                        );
                        r.draw_text(
                            &chip.label,
                            fr,
                            TextStyle::Micro,
                            if hov { fg } else { dim },
                            TextAlign::Center,
                            true,
                        );
                    }
                    hits.push(HitBox {
                        rect: fr,
                        action: UiAction::PluginAction {
                            plugin_id: plugin.manifest.id.clone(),
                            action_id: chip.id.clone(),
                        },
                    });
                    fx += cw + 5.0;
                }
            }

            let cards_top = if has_bar { area.top + bar_h + 8.0 } else { area.top };
            let cards_h = (area.bottom - cards_top).max(96.0);

            if items.is_empty() {
                let empty_r = rect(area.left, cards_top, w, cards_h);
                r.fill_rounded_rect(empty_r, 14.0, surf);
                r.stroke_rounded_rect(
                    empty_r,
                    14.0,
                    1.0,
                    ctx.palette.border.with_alpha(ctx.palette.border.a * alpha),
                );
                r.draw_text(empty_text, empty_r, TextStyle::Body, dim, TextAlign::Center, true);
                return;
            }

            let gap = 6.0;
            let row_count = 3usize;
            let card_h = ((cards_h - gap * (row_count as f32 - 1.0)) / row_count as f32).max(34.0);
            let tone_color = |t: &str| match t {
                "good" => ctx.palette.success.with_alpha(alpha),
                "warn" => ctx.palette.warning.with_alpha(alpha),
                "danger" => ctx.palette.danger.with_alpha(alpha),
                "muted" => dim,
                _ => accent,
            };

            for (i, item) in items.iter().take(row_count).enumerate() {
                let cy = cards_top + i as f32 * (card_h + gap);
                let cr = rect(area.left, cy, w, card_h);
                let clickable = !item.action_id.is_empty();
                let hov = clickable && is_hovered(ctx.hover_pos, cr);

                r.fill_rounded_rect(
                    cr,
                    11.0,
                    if hov {
                        ctx.palette.surface_hover.with_alpha(ctx.palette.surface_hover.a * alpha)
                    } else {
                        surf
                    },
                );
                r.stroke_rounded_rect(
                    cr,
                    11.0,
                    1.0,
                    ctx.palette.border.with_alpha(ctx.palette.border.a * alpha),
                );

                let mut left_x = cr.left + 10.0;
                if !item.badge.is_empty() {
                    let bw = if item.badge.chars().count() <= 2 { 26.0 } else { 36.0 };
                    let bh = 22.0;
                    let br = rect(left_x, cr.top + (card_h - bh) * 0.5, bw, bh);
                    let bc = tone_color(&item.badge_tone);
                    r.fill_rounded_rect(br, 6.0, bc.with_alpha(0.16 * alpha));
                    r.draw_text(&item.badge, br, TextStyle::Micro, bc, TextAlign::Center, true);
                    left_x = br.right + 10.0;
                }

                let mut right_x = cr.right - 10.0;
                if !item.pill.is_empty() {
                    let pw = (item.pill.chars().count() as f32 * 6.2 + 14.0).clamp(48.0, 86.0);
                    let ph = 20.0;
                    let pr = rect(right_x - pw, cr.top + (card_h - ph) * 0.5, pw, ph);
                    let pc = tone_color(&item.pill_tone);
                    r.fill_rounded_rect(pr, 6.0, pc.with_alpha(0.16 * alpha));
                    r.draw_text(&item.pill, pr, TextStyle::Micro, pc, TextAlign::Center, true);
                    right_x = pr.left - 8.0;
                }

                if !item.value.is_empty() {
                    let vw = (item.value.chars().count() as f32 * 7.8 + 8.0).clamp(44.0, 96.0);
                    let vr = rect(right_x - vw, cr.top, vw, card_h);
                    r.draw_text(&item.value, vr, TextStyle::BodyMedium, fg, TextAlign::Right, true);
                    right_x = vr.left - 8.0;
                }

                let title_w = (right_x - left_x).max(40.0);
                if item.subtitle.is_empty() {
                    r.draw_text(
                        &item.title,
                        rect(left_x, cr.top, title_w, card_h),
                        TextStyle::BodyMedium,
                        fg,
                        TextAlign::Left,
                        true,
                    );
                } else {
                    r.draw_text(
                        &item.title,
                        rect(left_x, cr.top + 4.0, title_w, card_h * 0.52),
                        TextStyle::BodyMedium,
                        fg,
                        TextAlign::Left,
                        true,
                    );
                    r.draw_text(
                        &item.subtitle,
                        rect(left_x, cr.top + card_h * 0.50, title_w, card_h * 0.44),
                        TextStyle::Micro,
                        dim,
                        TextAlign::Left,
                        true,
                    );
                }

                if let Some(p) = item.progress {
                    let bar_r = rect(cr.left + 10.0, cr.bottom - 5.0, w - 20.0, 3.0);
                    r.fill_rounded_rect(bar_r, 1.5, ctx.palette.surface_hover.mul_alpha(alpha));
                    if p > 0.01 {
                        r.fill_rounded_rect(
                            rect(bar_r.left, bar_r.top, ((bar_r.right - bar_r.left) * p).max(4.0), 3.0),
                            1.5,
                            accent,
                        );
                    }
                }

                if clickable {
                    hits.push(HitBox {
                        rect: cr,
                        action: UiAction::PluginAction {
                            plugin_id: plugin.manifest.id.clone(),
                            action_id: item.action_id.clone(),
                        },
                    });
                }
            }
            return;
        }

        // Audio & Microphone Control Panel (Redesigned: click-to-seek slider + unified output bar)
        if let Some(PluginNode::AudioPanel {
            mic_available,
            mic_muted,
            mic_name,
            master_volume,
            master_muted,
            outputs,
        }) = plugin
            .tree
            .nodes
            .iter()
            .find(|n| matches!(n, PluginNode::AudioPanel { .. }))
        {
            let gap = 10.0;
            let out_h = 30.0;
            let top_h = (area.bottom - area.top - out_h - 10.0).max(88.0);
            let half_w = (w - gap) * 0.5;

            // Left Card: Interactive Microphone Mute Card
            let mic_r = rect(area.left, area.top, half_w, top_h);
            let mic_hov = *mic_available && is_hovered(ctx.hover_pos, mic_r);
            let mic_col = if !*mic_available {
                dim
            } else if *mic_muted {
                ctx.palette.danger.with_alpha(alpha)
            } else {
                ctx.palette.success.with_alpha(alpha)
            };
            r.fill_rounded_rect(
                mic_r,
                14.0,
                if mic_hov {
                    ctx.palette.surface_hover.with_alpha(ctx.palette.surface_hover.a * alpha)
                } else {
                    surf
                },
            );
            r.stroke_rounded_rect(
                mic_r,
                14.0,
                1.0,
                if *mic_available && *mic_muted {
                    ctx.palette.danger.with_alpha(alpha * 0.5)
                } else {
                    ctx.palette.border.with_alpha(ctx.palette.border.a * alpha)
                },
            );

            // Soft circular icon badge
            let icon_cx = mic_r.left + 32.0;
            let icon_cy = mic_r.top + top_h * 0.5;
            r.fill_circle(icon_cx, icon_cy, 19.0, mic_col.with_alpha(0.14 * alpha));
            icons::draw_lyrics_mic(r, icon_cx, icon_cy, 16.0, mic_col);
            if *mic_available && *mic_muted {
                r.draw_line(
                    icon_cx - 8.5,
                    icon_cy + 8.5,
                    icon_cx + 8.5,
                    icon_cy - 8.5,
                    1.8,
                    mic_col,
                );
            }

            let mic_title = if !*mic_available {
                "Mikrofon Yok"
            } else if *mic_muted {
                "Mikrofon Kapalı"
            } else {
                "Mikrofon Açık"
            };
            r.draw_text(
                mic_title,
                rect(mic_r.left + 60.0, mic_r.top + top_h * 0.5 - 20.0, half_w - 72.0, 20.0),
                TextStyle::Subtitle,
                if *mic_muted { mic_col } else { fg },
                TextAlign::Left,
                true,
            );
            let mic_sub = if mic_name.is_empty() {
                "Tıkla: Sustur / Aç"
            } else {
                mic_name.as_str()
            };
            r.draw_text(
                mic_sub,
                rect(mic_r.left + 60.0, mic_r.top + top_h * 0.5 + 2.0, half_w - 72.0, 18.0),
                TextStyle::Caption,
                dim,
                TextAlign::Left,
                true,
            );
            if *mic_available {
                hits.push(HitBox {
                    rect: mic_r,
                    action: UiAction::PluginAction {
                        plugin_id: plugin.manifest.id.clone(),
                        action_id: "toggle_mic".to_string(),
                    },
                });
            }

            // Right Card: Master Volume with direct click-to-seek slider bar
            let vol_r = rect(area.left + half_w + gap, area.top, half_w, top_h);
            r.fill_rounded_rect(vol_r, 14.0, surf);
            r.stroke_rounded_rect(
                vol_r,
                14.0,
                1.0,
                ctx.palette.border.with_alpha(ctx.palette.border.a * alpha),
            );
            let pct_str = if *master_muted {
                "Sessiz".to_string()
            } else {
                format!("%{}", (*master_volume * 100.0).round() as i32)
            };
            r.draw_text(
                "Ana Ses",
                rect(vol_r.left + 14.0, vol_r.top + 13.0, 80.0, 18.0),
                TextStyle::Caption,
                dim,
                TextAlign::Left,
                true,
            );
            // Mute pill button on top-right
            let mute_r = rect(vol_r.right - 66.0, vol_r.top + 10.0, 54.0, 22.0);
            draw_text_btn(
                r,
                ctx,
                mute_r,
                if *master_muted { "Aç" } else { "Sustur" },
                *master_muted,
                alpha,
            );
            hits.push(HitBox {
                rect: mute_r,
                action: UiAction::PluginAction {
                    plugin_id: plugin.manifest.id.clone(),
                    action_id: "toggle_master".to_string(),
                },
            });

            // Big crisp volume percentage
            r.draw_text(
                &pct_str,
                rect(vol_r.left + 14.0, vol_r.top + 32.0, 100.0, 26.0),
                TextStyle::MetricValue,
                if *master_muted {
                    ctx.palette.danger.with_alpha(alpha)
                } else {
                    fg
                },
                TextAlign::Left,
                true,
            );

            // Direct click-to-seek slider track + knob
            let track_left = vol_r.left + 14.0;
            let track_w = half_w - 28.0;
            let track_y = vol_r.bottom - 18.0;
            let bar_r = rect(track_left, track_y, track_w, 8.0);
            r.fill_rounded_rect(bar_r, 4.0, ctx.palette.surface_hover.mul_alpha(alpha));
            let fill_ratio = if *master_muted { 0.0 } else { *master_volume };
            if fill_ratio > 0.01 {
                let fw = (track_w * fill_ratio).max(8.0);
                r.fill_rounded_rect(rect(track_left, track_y, fw, 8.0), 4.0, accent);
                let max_knob = (track_w - 4.0).max(6.0);
                r.fill_circle(
                    track_left + fw.clamp(6.0, max_knob),
                    track_y + 4.0,
                    6.0,
                    crate::config::theme::Color::from_rgb(255, 255, 255).with_alpha(alpha),
                );
            }
            hits.push(HitBox {
                rect: rect(track_left - 4.0, track_y - 8.0, track_w + 8.0, 24.0),
                action: UiAction::AudioSetVolume {
                    left: track_left,
                    width: track_w,
                },
            });

            // Bottom row: Unified segmented output device bar
            let out_y = area.top + top_h + 10.0;
            let seg_r = rect(area.left, out_y, w, out_h);
            r.fill_rounded_rect(seg_r, 10.0, surf);
            r.stroke_rounded_rect(
                seg_r,
                10.0,
                1.0,
                ctx.palette.border.with_alpha(ctx.palette.border.a * alpha),
            );
            if !outputs.is_empty() {
                let count = outputs.len().min(3) as f32;
                let ogap = 3.0;
                let ow = (w - 6.0 - ogap * (count - 1.0)) / count;
                for (oi, out) in outputs.iter().take(3).enumerate() {
                    let or = rect(seg_r.left + 3.0 + oi as f32 * (ow + ogap), seg_r.top + 3.0, ow, out_h - 6.0);
                    let hov = is_hovered(ctx.hover_pos, or);
                    if out.active {
                        r.fill_rounded_rect(or, 7.0, accent);
                    } else if hov {
                        r.fill_rounded_rect(
                            or,
                            7.0,
                            ctx.palette.surface_hover.with_alpha(ctx.palette.surface_hover.a * alpha),
                        );
                    }
                    r.draw_text(
                        &out.label,
                        or,
                        TextStyle::Caption,
                        if out.active {
                            on_accent
                        } else if hov {
                            fg
                        } else {
                            dim
                        },
                        TextAlign::Center,
                        true,
                    );
                    hits.push(HitBox {
                        rect: or,
                        action: UiAction::PluginAction {
                            plugin_id: plugin.manifest.id.clone(),
                            action_id: out.id.clone(),
                        },
                    });
                }
            }
            return;
        }

        // Live Ping & Network Quality Panel (Unified telemetry card)
        if let Some(PluginNode::PingPanel {
            targets,
            running,
            current_text,
            tone,
            avg_text,
            jitter_text,
            loss_text,
            history,
        }) = plugin
            .tree
            .nodes
            .iter()
            .find(|n| matches!(n, PluginNode::PingPanel { .. }))
        {
            let card_r = rect(area.left, area.top, w, area.bottom - area.top);
            r.fill_rounded_rect(card_r, 14.0, surf);
            r.stroke_rounded_rect(
                card_r,
                14.0,
                1.0,
                ctx.palette.border.with_alpha(ctx.palette.border.a * alpha),
            );

            // Integrated top header inside the card: targets (left) + Pause/Resume (right)
            let hdr_y = card_r.top + 10.0;
            let bar_h = 22.0;
            let toggle_r = rect(card_r.right - 82.0, hdr_y, 70.0, bar_h);
            draw_text_btn(
                r,
                ctx,
                toggle_r,
                if *running { "Durdur" } else { "Başlat" },
                !*running,
                alpha,
            );
            hits.push(HitBox {
                rect: toggle_r,
                action: UiAction::PluginAction {
                    plugin_id: plugin.manifest.id.clone(),
                    action_id: "toggle_run".to_string(),
                },
            });

            let mut tx = card_r.left + 12.0;
            for t in targets {
                let tw = (t.label.chars().count() as f32 * 6.8 + 18.0).clamp(58.0, 88.0);
                let tr = rect(tx, hdr_y, tw, bar_h);
                draw_text_btn(r, ctx, tr, &t.label, t.active, alpha);
                hits.push(HitBox {
                    rect: tr,
                    action: UiAction::PluginAction {
                        plugin_id: plugin.manifest.id.clone(),
                        action_id: t.id.clone(),
                    },
                });
                tx += tw + 5.0;
            }

            let div_y = hdr_y + bar_h + 8.0;
            r.draw_line(
                card_r.left + 12.0,
                div_y,
                card_r.right - 12.0,
                div_y,
                1.0,
                ctx.palette.border.with_alpha(ctx.palette.border.a * alpha * 0.7),
            );

            let tone_col = match tone.as_str() {
                "good" => ctx.palette.success.with_alpha(alpha),
                "warn" => ctx.palette.warning.with_alpha(alpha),
                "danger" => ctx.palette.danger.with_alpha(alpha),
                _ => dim,
            };

            let body_top = div_y + 8.0;
            let body_h = (card_r.bottom - body_top - 10.0).max(60.0);
            r.draw_text(
                current_text,
                rect(card_r.left + 16.0, body_top + 4.0, 170.0, 40.0),
                TextStyle::HeroClock,
                tone_col,
                TextAlign::Left,
                true,
            );
            let stats = format!("{}  ·  {}  ·  {}", avg_text, jitter_text, loss_text);
            r.draw_text(
                &stats,
                rect(card_r.left + 16.0, card_r.bottom - 26.0, 220.0, 18.0),
                TextStyle::Caption,
                dim,
                TextAlign::Left,
                true,
            );

            // Wide right-side live sparkline
            let spark_r = rect(card_r.left + 204.0, body_top + 4.0, w - 218.0, body_h - 8.0);
            let max_ms = history
                .iter()
                .copied()
                .fold(60.0f32, f32::max)
                .max(40.0);
            let hist_deque: std::collections::VecDeque<f32> = history.iter().copied().collect();
            r.draw_sparkline(spark_r, &hist_deque, max_ms * 1.15, tone_col);
            return;
        }

        // Quick Timer & Stopwatch Panel
        if let Some(PluginNode::TimerPanel {
            is_stopwatch,
            running,
            display_text,
            progress,
            preset_mins,
            lap_text,
            finished,
        }) = plugin
            .tree
            .nodes
            .iter()
            .find(|n| matches!(n, PluginNode::TimerPanel { .. }))
        {
            let card_r = rect(area.left, area.top, w, area.bottom - area.top);
            r.fill_rounded_rect(card_r, 14.0, surf);
            r.stroke_rounded_rect(
                card_r,
                14.0,
                1.0,
                if *finished {
                    ctx.palette.success.with_alpha(alpha * 0.6)
                } else {
                    ctx.palette.border.with_alpha(ctx.palette.border.a * alpha)
                },
            );

            // Top row inside card: Mode switch (left) + presets or Lap badge (right)
            let hdr_y = card_r.top + 10.0;
            let bar_h = 22.0;
            let cd_r = rect(card_r.left + 12.0, hdr_y, 76.0, bar_h);
            let sw_r = rect(cd_r.right + 5.0, hdr_y, 78.0, bar_h);
            draw_text_btn(r, ctx, cd_r, "Geri Sayım", !*is_stopwatch, alpha);
            draw_text_btn(r, ctx, sw_r, "Kronometre", *is_stopwatch, alpha);
            hits.push(HitBox {
                rect: cd_r,
                action: UiAction::PluginAction {
                    plugin_id: plugin.manifest.id.clone(),
                    action_id: "mode_cd".to_string(),
                },
            });
            hits.push(HitBox {
                rect: sw_r,
                action: UiAction::PluginAction {
                    plugin_id: plugin.manifest.id.clone(),
                    action_id: "mode_sw".to_string(),
                },
            });

            if !*is_stopwatch {
                let presets = [(5u32, "5dk", "preset_5"), (15, "15dk", "preset_15"), (25, "25dk", "preset_25"), (45, "45dk", "preset_45")];
                let pw = 42.0;
                let mut px = card_r.right - 12.0 - (presets.len() as f32 * pw + (presets.len() as f32 - 1.0) * 4.0);
                for (mins, lbl, act) in presets {
                    let pr = rect(px, hdr_y, pw, bar_h);
                    draw_text_btn(r, ctx, pr, lbl, *preset_mins == mins && *running, alpha);
                    hits.push(HitBox {
                        rect: pr,
                        action: UiAction::PluginAction {
                            plugin_id: plugin.manifest.id.clone(),
                            action_id: act.to_string(),
                        },
                    });
                    px += pw + 4.0;
                }
            } else if !lap_text.is_empty() {
                r.draw_text(
                    lap_text,
                    rect(card_r.right - 130.0, hdr_y, 118.0, bar_h),
                    TextStyle::Caption,
                    accent,
                    TextAlign::Right,
                    true,
                );
            }

            let div_y = hdr_y + bar_h + 8.0;
            r.draw_line(
                card_r.left + 12.0,
                div_y,
                card_r.right - 12.0,
                div_y,
                1.0,
                ctx.palette.border.with_alpha(ctx.palette.border.a * alpha * 0.7),
            );

            // Big time display (left) + clean controls (right)
            let time_col = if *finished {
                ctx.palette.success.with_alpha(alpha)
            } else {
                fg
            };
            r.draw_text(
                display_text,
                rect(card_r.left + 18.0, div_y + 10.0, 210.0, 46.0),
                TextStyle::HeroClock,
                time_col,
                TextAlign::Left,
                true,
            );

            let btn_y = div_y + 20.0;
            let btn_h = 30.0;
            let reset_r = rect(card_r.right - 84.0, btn_y, 72.0, btn_h);
            let main_r = rect(reset_r.left - 8.0 - 92.0, btn_y, 92.0, btn_h);
            let extra_r = rect(main_r.left - 8.0 - 54.0, btn_y, 54.0, btn_h);

            draw_text_btn(
                r,
                ctx,
                extra_r,
                if *is_stopwatch { "Tur" } else { "+1dk" },
                false,
                alpha,
            );
            draw_text_btn(
                r,
                ctx,
                main_r,
                if *running { "Duraklat" } else { "Başlat" },
                true,
                alpha,
            );
            draw_text_btn(r, ctx, reset_r, "Sıfırla", false, alpha);

            hits.push(HitBox {
                rect: extra_r,
                action: UiAction::PluginAction {
                    plugin_id: plugin.manifest.id.clone(),
                    action_id: if *is_stopwatch { "lap" } else { "add_1" }.to_string(),
                },
            });
            hits.push(HitBox {
                rect: main_r,
                action: UiAction::PluginAction {
                    plugin_id: plugin.manifest.id.clone(),
                    action_id: "toggle".to_string(),
                },
            });
            hits.push(HitBox {
                rect: reset_r,
                action: UiAction::PluginAction {
                    plugin_id: plugin.manifest.id.clone(),
                    action_id: "reset".to_string(),
                },
            });

            // Bottom thin progress bar
            let bar_r = rect(card_r.left + 16.0, card_r.bottom - 13.0, w - 32.0, 4.0);
            r.fill_rounded_rect(bar_r, 2.0, ctx.palette.surface_hover.mul_alpha(alpha));
            if *progress > 0.01 {
                r.fill_rounded_rect(
                    rect(bar_r.left, bar_r.top, ((bar_r.right - bar_r.left) * *progress).max(6.0), 4.0),
                    2.0,
                    if *finished { ctx.palette.success.with_alpha(alpha) } else { accent },
                );
            }
            return;
        }

        // Instant Clipboard Translator Panel
        if let Some(PluginNode::TranslatePanel {
            direction,
            source_text,
            translated_text,
            detected_lang,
            loading,
            copied_flash,
            error,
        }) = plugin
            .tree
            .nodes
            .iter()
            .find(|n| matches!(n, PluginNode::TranslatePanel { .. }))
        {
            let card_r = rect(area.left, area.top, w, area.bottom - area.top);
            r.fill_rounded_rect(card_r, 14.0, surf);
            r.stroke_rounded_rect(
                card_r,
                14.0,
                1.0,
                ctx.palette.border.with_alpha(ctx.palette.border.a * alpha),
            );

            let hdr_y = card_r.top + 10.0;
            let bar_h = 22.0;
            let dir_lbl = if direction == "to_en" {
                "TR → EN"
            } else if !detected_lang.is_empty() {
                "Oto → TR"
            } else {
                "EN → TR"
            };
            let dir_r = rect(card_r.left + 12.0, hdr_y, 82.0, bar_h);
            draw_text_btn(r, ctx, dir_r, dir_lbl, true, alpha);
            hits.push(HitBox {
                rect: dir_r,
                action: UiAction::PluginAction {
                    plugin_id: plugin.manifest.id.clone(),
                    action_id: "toggle_dir".to_string(),
                },
            });

            if !detected_lang.is_empty() {
                r.draw_text(
                    &format!("Algılanan: {}", detected_lang),
                    rect(dir_r.right + 10.0, hdr_y, 130.0, bar_h),
                    TextStyle::Micro,
                    dim,
                    TextAlign::Left,
                    true,
                );
            }

            if !translated_text.is_empty() {
                let copy_r = rect(card_r.right - 92.0, hdr_y, 80.0, bar_h);
                draw_text_btn(
                    r,
                    ctx,
                    copy_r,
                    if *copied_flash { "Kopyalandı" } else { "Kopyala" },
                    *copied_flash,
                    alpha,
                );
                hits.push(HitBox {
                    rect: copy_r,
                    action: UiAction::PluginAction {
                        plugin_id: plugin.manifest.id.clone(),
                        action_id: "copy".to_string(),
                    },
                });
            }

            let div_y = hdr_y + bar_h + 8.0;
            r.draw_line(
                card_r.left + 12.0,
                div_y,
                card_r.right - 12.0,
                div_y,
                1.0,
                ctx.palette.border.with_alpha(ctx.palette.border.a * alpha * 0.7),
            );

            if source_text.is_empty() {
                r.draw_text(
                    "Herhangi bir metni Ctrl+C ile kopyalayın; burada anında çevrilir.",
                    rect(card_r.left + 16.0, div_y + 12.0, w - 32.0, card_r.bottom - div_y - 24.0),
                    TextStyle::Body,
                    dim,
                    TextAlign::Center,
                    false,
                );
            } else {
                r.draw_text(
                    source_text,
                    rect(card_r.left + 14.0, div_y + 8.0, w - 28.0, 26.0),
                    TextStyle::Caption,
                    dim,
                    TextAlign::Left,
                    true,
                );
                let out_msg = if *loading {
                    "Çevriliyor..."
                } else if !error.is_empty() {
                    error.as_str()
                } else {
                    translated_text.as_str()
                };
                r.draw_text(
                    out_msg,
                    rect(card_r.left + 14.0, div_y + 36.0, w - 28.0, (card_r.bottom - div_y - 44.0).max(32.0)),
                    TextStyle::Subtitle,
                    if *loading { dim } else { fg },
                    TextAlign::Left,
                    false,
                );
            }
            return;
        }

        // Screen Color Picker (Eyedropper) Panel
        if let Some(PluginNode::ColorPickerPanel {
            has_color,
            hex,
            rgb_css,
            copied_label,
            history,
        }) = plugin
            .tree
            .nodes
            .iter()
            .find(|n| matches!(n, PluginNode::ColorPickerPanel { .. }))
        {
            let card_r = rect(area.left, area.top, w, area.bottom - area.top);
            r.fill_rounded_rect(card_r, 14.0, surf);
            r.stroke_rounded_rect(
                card_r,
                14.0,
                1.0,
                ctx.palette.border.with_alpha(ctx.palette.border.a * alpha),
            );

            let top_y = card_r.top + 14.0;
            let swatch_sz = 54.0;
            let swatch_r = rect(card_r.left + 14.0, top_y, swatch_sz, swatch_sz);
            let picked_col = if *has_color {
                crate::config::theme::Color::from_hex(hex)
                    .unwrap_or(ctx.palette.accent)
                    .with_alpha(alpha)
            } else {
                ctx.palette.surface_hover.mul_alpha(alpha)
            };
            r.fill_rounded_rect(swatch_r, 12.0, picked_col);
            r.stroke_rounded_rect(
                swatch_r,
                12.0,
                1.0,
                crate::config::theme::Color::from_rgb(255, 255, 255).with_alpha(0.2 * alpha),
            );

            // Pick Color primary CTA on right
            let pick_r = rect(card_r.right - 118.0, top_y + 10.0, 104.0, 34.0);
            draw_text_btn(r, ctx, pick_r, "Renk Yakala", true, alpha);
            hits.push(HitBox {
                rect: pick_r,
                action: UiAction::PickScreenColor,
            });

            if *has_color {
                let info_x = swatch_r.right + 14.0;
                let hex_btn = rect(info_x, top_y + 2.0, 96.0, 24.0);
                let rgb_btn = rect(hex_btn.right + 6.0, top_y + 2.0, 144.0, 24.0);
                draw_text_btn(r, ctx, hex_btn, hex, false, alpha);
                draw_text_btn(r, ctx, rgb_btn, rgb_css, false, alpha);
                hits.push(HitBox {
                    rect: hex_btn,
                    action: UiAction::PluginAction {
                        plugin_id: plugin.manifest.id.clone(),
                        action_id: "copy_hex".to_string(),
                    },
                });
                hits.push(HitBox {
                    rect: rgb_btn,
                    action: UiAction::PluginAction {
                        plugin_id: plugin.manifest.id.clone(),
                        action_id: "copy_rgb".to_string(),
                    },
                });
                if !copied_label.is_empty() {
                    r.draw_text(
                        copied_label,
                        rect(info_x, top_y + 32.0, 240.0, 18.0),
                        TextStyle::Caption,
                        ctx.palette.success.with_alpha(alpha),
                        TextAlign::Left,
                        true,
                    );
                }
            } else {
                r.draw_text(
                    "Ekrandaki herhangi bir pikselden renk yakalayın",
                    rect(swatch_r.right + 14.0, top_y + 16.0, 270.0, 22.0),
                    TextStyle::Body,
                    dim,
                    TextAlign::Left,
                    true,
                );
            }

            // Bottom recent colors strip (up to 6)
            let div_y = top_y + swatch_sz + 14.0;
            r.draw_line(
                card_r.left + 14.0,
                div_y,
                card_r.right - 14.0,
                div_y,
                1.0,
                ctx.palette.border.with_alpha(ctx.palette.border.a * alpha * 0.7),
            );

            let row_y = div_y + 10.0;
            r.draw_text(
                "Son Renkler",
                rect(card_r.left + 14.0, row_y, 82.0, 24.0),
                TextStyle::Caption,
                dim,
                TextAlign::Left,
                true,
            );
            let mut hx = card_r.left + 100.0;
            for (hi, hhex) in history.iter().take(6).enumerate() {
                let hr = rect(hx, row_y, 62.0, 24.0);
                let col = crate::config::theme::Color::from_hex(hhex)
                    .unwrap_or(ctx.palette.accent)
                    .with_alpha(alpha);
                let hov = is_hovered(ctx.hover_pos, hr);
                r.fill_rounded_rect(
                    hr,
                    7.0,
                    if hov {
                        ctx.palette.surface_hover.with_alpha(ctx.palette.surface_hover.a * alpha)
                    } else {
                        col.with_alpha(0.18 * alpha)
                    },
                );
                r.fill_circle(hr.left + 11.0, hr.top + 12.0, 5.5, col);
                r.draw_text(
                    hhex,
                    rect(hr.left + 18.0, hr.top, 42.0, 24.0),
                    TextStyle::Micro,
                    fg,
                    TextAlign::Left,
                    true,
                );
                hits.push(HitBox {
                    rect: hr,
                    action: UiAction::PluginAction {
                        plugin_id: plugin.manifest.id.clone(),
                        action_id: format!("hist_{}", hi),
                    },
                });
                hx += 67.0;
            }
            return;
        }

        let card = area;
        r.fill_rounded_rect(card, 14.0, surf);

        let mut y = card.top + 14.0;
        let inner_x = card.left + 16.0;
        let inner_w = w - 32.0;

        for node in &plugin.tree.nodes {
            match node {
                PluginNode::Heading(t) => {
                    r.draw_text(t, rect(inner_x, y, inner_w, 24.0), TextStyle::Subtitle, fg, TextAlign::Left, true);
                    y += 28.0;
                }
                PluginNode::Label { text, muted } => {
                    r.draw_text(
                        text,
                        rect(inner_x, y, inner_w, 20.0),
                        TextStyle::Body,
                        if *muted { dim } else { fg },
                        TextAlign::Left,
                        true,
                    );
                    y += 24.0;
                }
                PluginNode::Metric { label, value } => {
                    r.draw_text(
                        label,
                        rect(inner_x, y, inner_w * 0.6, 30.0),
                        TextStyle::Body,
                        dim,
                        TextAlign::Left,
                        true,
                    );
                    r.draw_text(
                        value,
                        rect(inner_x + inner_w * 0.5, y, inner_w * 0.5, 34.0),
                        TextStyle::MetricValue,
                        fg,
                        TextAlign::Right,
                        true,
                    );
                    y += 40.0;
                }
                PluginNode::Progress(v) => {
                    let pr = rect(inner_x, y + 4.0, inner_w, 7.0);
                    r.fill_rounded_rect(pr, 3.5, ctx.palette.surface_hover.mul_alpha(alpha));
                    r.fill_rounded_rect(
                        rect(inner_x, y + 4.0, (inner_w * *v).max(6.0), 7.0),
                        3.5,
                        accent,
                    );
                    y += 22.0;
                }
                PluginNode::GaugeRow {
                    label,
                    detail,
                    value,
                    progress,
                    tone,
                } => {
                    let bar_col = match tone.as_str() {
                        "good" => ctx.palette.success.with_alpha(alpha),
                        "warn" => ctx.palette.warning.with_alpha(alpha),
                        "danger" => ctx.palette.danger.with_alpha(alpha),
                        "muted" => dim.with_alpha(alpha * 0.45),
                        _ => accent,
                    };
                    let val_col = match tone.as_str() {
                        "muted" => dim,
                        "danger" => ctx.palette.danger.with_alpha(alpha),
                        "warn" => ctx.palette.warning.with_alpha(alpha),
                        "good" => ctx.palette.success.with_alpha(alpha),
                        _ => fg,
                    };
                    let title_col = if tone == "muted" { dim } else { fg };

                    // Top line: Device name (left) + subtle detail (middle-left) + Value % (right)
                    r.draw_text(
                        label,
                        rect(inner_x, y, inner_w * 0.56, 18.0),
                        TextStyle::BodyMedium,
                        title_col,
                        TextAlign::Left,
                        true,
                    );
                    r.draw_text(
                        value,
                        rect(inner_x + inner_w * 0.72, y, inner_w * 0.28, 18.0),
                        TextStyle::BodyMedium,
                        val_col,
                        TextAlign::Right,
                        true,
                    );
                    if !detail.is_empty() {
                        r.draw_text(
                            detail,
                            rect(inner_x, y + 15.0, inner_w * 0.72, 12.0),
                            TextStyle::Micro,
                            dim,
                            TextAlign::Left,
                            true,
                        );
                    }
                    let bar_y = if detail.is_empty() { y + 20.0 } else { y + 29.0 };
                    let track = rect(inner_x, bar_y, inner_w, 4.0);
                    r.fill_rounded_rect(track, 2.0, ctx.palette.surface_hover.mul_alpha(alpha));
                    if let Some(p) = progress {
                        if *p > 0.01 {
                            r.fill_rounded_rect(
                                rect(inner_x, bar_y, (inner_w * *p).max(5.0), 4.0),
                                2.0,
                                bar_col,
                            );
                        }
                    }
                    y += if detail.is_empty() { 30.0 } else { 39.0 };
                }
                PluginNode::DeviceCards(_) => {}
                PluginNode::MatchCards { .. } => {}
                PluginNode::ListCards { .. } => {}
                PluginNode::AudioPanel { .. } => {}
                PluginNode::PingPanel { .. } => {}
                PluginNode::TimerPanel { .. } => {}
                PluginNode::TranslatePanel { .. } => {}
                PluginNode::ColorPickerPanel { .. } => {}
                PluginNode::Buttons(btns) => {
                    if btns.is_empty() {
                        continue;
                    }
                    let gap = 8.0;
                    let bw = ((inner_w - gap * (btns.len() as f32 - 1.0)) / btns.len() as f32)
                        .clamp(70.0, 140.0);
                    for (i, b) in btns.iter().enumerate() {
                        let br = rect(inner_x + i as f32 * (bw + gap), y + 4.0, bw, 30.0);
                        draw_text_btn(r, ctx, br, &b.label, b.primary, alpha);
                        hits.push(HitBox {
                            rect: br,
                            action: UiAction::PluginAction {
                                plugin_id: plugin.manifest.id.clone(),
                                action_id: b.id.clone(),
                            },
                        });
                    }
                    y += 42.0;
                }
                PluginNode::PillBadge(_) => {}
            }
        }
    }
}

fn draw_metric_ticker(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    bounds: D2D_RECT_F,
    ticker: &crate::ui::animation::MetricTicker,
    fallback: &str,
    fg: crate::config::theme::Color,
    alpha: f32,
) {
    let t = ticker.t.clamp(0.0, 1.0);
    if !ctx.cfg.smooth_metrics || t >= 0.999 || ticker.curr.is_empty() {
        r.draw_text(fallback, bounds, TextStyle::MetricValue, fg, TextAlign::Left, true);
        return;
    }

    let inv = 1.0 - t;
    let eased = 1.0 - inv * inv * inv;

    r.draw_text(
        &ticker.prev,
        bounds,
        TextStyle::MetricValue,
        fg.with_alpha(alpha * (1.0 - eased)),
        TextAlign::Left,
        true,
    );
    r.draw_text(
        &ticker.curr,
        bounds,
        TextStyle::MetricValue,
        fg.with_alpha(alpha * eased),
        TextAlign::Left,
        true,
    );
}

fn draw_rolling_clock(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    bounds: D2D_RECT_F,
    time_str: &str,
    fg: crate::config::theme::Color,
    alpha: f32,
) {
    let t = ctx.anim.clock_t.clamp(0.0, 1.0);
    if !ctx.cfg.smooth_metrics {
        r.draw_text(time_str, bounds, TextStyle::HeroClock, fg, TextAlign::Left, true);
        return;
    }

    let settled = t >= 0.999
        || ctx.anim.clock_prev.len() != ctx.anim.clock_curr.len()
        || ctx.anim.clock_curr != time_str;
    let inv = 1.0 - t;
    let eased = 1.0 - inv * inv * inv;
    let h = bounds.bottom - bounds.top;

    // Consistent fixed-pitch character boxes in both settled & animating states prevents horizontal layout jump
    let mut x = bounds.left;
    let mut buf = [0u8; 4];
    if settled {
        for ch in time_str.chars() {
            let cw = if ch == ':' { 11.0 } else { 20.5 };
            let s = ch.encode_utf8(&mut buf);
            r.draw_text(s, rect(x, bounds.top, cw, h), TextStyle::HeroClock, fg, TextAlign::Center, true);
            x += cw;
        }
        return;
    }

    for (old_ch, new_ch) in ctx.anim.clock_prev.chars().zip(ctx.anim.clock_curr.chars()) {
        let cw = if new_ch == ':' { 11.0 } else { 20.5 };
        if old_ch == new_ch {
            let s = new_ch.encode_utf8(&mut buf);
            r.draw_text(
                s,
                rect(x, bounds.top, cw, h),
                TextStyle::HeroClock,
                fg,
                TextAlign::Center,
                true,
            );
        } else {
            let old_s = old_ch.encode_utf8(&mut buf);
            r.draw_text(
                old_s,
                rect(x, bounds.top, cw, h),
                TextStyle::HeroClock,
                fg.with_alpha(alpha * (1.0 - eased)),
                TextAlign::Center,
                true,
            );
            let new_s = new_ch.encode_utf8(&mut buf);
            r.draw_text(
                new_s,
                rect(x, bounds.top, cw, h),
                TextStyle::HeroClock,
                fg.with_alpha(alpha * eased),
                TextAlign::Center,
                true,
            );
        }
        x += cw;
    }
}

fn is_hovered(hover: Option<(f32, f32)>, r: D2D_RECT_F) -> bool {
    hover
        .map(|(x, y)| x >= r.left && x <= r.right && y >= r.top && y <= r.bottom)
        .unwrap_or(false)
}

fn draw_ghost_circle_btn<F: FnOnce(&D2DRenderer, f32, f32, crate::config::theme::Color)>(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    b: D2D_RECT_F,
    primary: bool,
    alpha: f32,
    draw_fn: F,
) {
    let hovered = is_hovered(ctx.hover_pos, b);
    let cx = (b.left + b.right) * 0.5;
    let cy = (b.top + b.bottom) * 0.5;
    let rad = ((b.right - b.left).min(b.bottom - b.top)) * 0.5;

    if primary {
        let bg = ctx
            .palette
            .accent
            .with_alpha(if hovered { alpha * 0.88 } else { alpha });
        r.fill_circle(cx, cy, rad, bg);
        draw_fn(r, cx, cy, ctx.palette.accent_text.with_alpha(alpha));
    } else {
        if hovered {
            r.fill_circle(cx, cy, rad, ctx.palette.surface_hover.mul_alpha(alpha));
        }
        let fg = if hovered {
            ctx.palette.text_primary.with_alpha(alpha)
        } else {
            ctx.palette.text_secondary.with_alpha(alpha)
        };
        draw_fn(r, cx, cy, fg);
    }
}

fn draw_icon_btn<F: FnOnce(&D2DRenderer, f32, f32, crate::config::theme::Color)>(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    b: D2D_RECT_F,
    primary: bool,
    alpha: f32,
    draw_fn: F,
) {
    let hovered = is_hovered(ctx.hover_pos, b);
    let bg = if primary {
        ctx.palette.accent.with_alpha(if hovered { alpha * 0.9 } else { alpha })
    } else if hovered {
        ctx.palette.surface_hover.mul_alpha(alpha)
    } else {
        ctx.palette.surface.mul_alpha(alpha * 0.7)
    };
    let fg = if primary {
        ctx.palette.accent_text.with_alpha(alpha)
    } else {
        ctx.palette.text_primary.with_alpha(alpha)
    };
    r.fill_rounded_rect(b, 9.0, bg);
    draw_fn(
        r,
        (b.left + b.right) * 0.5,
        (b.top + b.bottom) * 0.5,
        fg,
    );
}

fn draw_icon_text_btn<F: FnOnce(&D2DRenderer, f32, f32, crate::config::theme::Color)>(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    b: D2D_RECT_F,
    label: &str,
    primary: bool,
    alpha: f32,
    draw_icon: F,
) {
    let hovered = is_hovered(ctx.hover_pos, b);
    let bg = if primary {
        ctx.palette.accent.with_alpha(alpha)
    } else if hovered {
        ctx.palette.surface_hover.mul_alpha(alpha)
    } else {
        ctx.palette.surface.mul_alpha(alpha)
    };
    let fg = if primary {
        ctx.palette.accent_text.with_alpha(alpha)
    } else {
        ctx.palette.text_primary.with_alpha(alpha)
    };
    r.fill_rounded_rect(b, 9.0, bg);
    let cy = (b.top + b.bottom) * 0.5;
    draw_icon(r, b.left + 16.0, cy, fg);
    r.draw_text(
        label,
        rect(b.left + 26.0, b.top, (b.right - b.left - 32.0).max(20.0), b.bottom - b.top),
        TextStyle::Caption,
        fg,
        TextAlign::Center,
        true,
    );
}

fn draw_text_btn(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    b: D2D_RECT_F,
    label: &str,
    primary: bool,
    alpha: f32,
) {
    let hovered = is_hovered(ctx.hover_pos, b);
    let bg = if primary {
        ctx.palette.accent.with_alpha(if hovered { alpha * 0.9 } else { alpha })
    } else if hovered {
        ctx.palette.surface_hover.mul_alpha(alpha)
    } else {
        ctx.palette.surface.mul_alpha(alpha * 0.85)
    };
    let fg = if primary {
        ctx.palette.accent_text.with_alpha(alpha)
    } else {
        ctx.palette.text_primary.with_alpha(alpha)
    };
    r.fill_rounded_rect(b, 8.0, bg);
    r.draw_text(label, b, TextStyle::Caption, fg, TextAlign::Center, true);
}

fn draw_winui3_slider(
    r: &D2DRenderer,
    track_r: D2D_RECT_F,
    ratio: f32,
    fill_color: crate::config::theme::Color,
    track_bg: crate::config::theme::Color,
    thumb_r: f32,
    alpha: f32,
) {
    let ratio = ratio.clamp(0.0, 1.0);
    let tw = (track_r.right - track_r.left).max(1.0);
    let th = (track_r.bottom - track_r.top).max(2.0);
    let cy = (track_r.top + track_r.bottom) * 0.5;
    r.fill_rounded_rect(track_r, th * 0.5, track_bg);
    let fill_w = (tw * ratio).max(0.0);
    if fill_w > 1.0 {
        r.fill_rounded_rect(
            rect(track_r.left, track_r.top, fill_w, th),
            th * 0.5,
            fill_color,
        );
    }
    let min_x = track_r.left + thumb_r * 0.5;
    let max_x = (track_r.right - thumb_r * 0.5).max(min_x);
    let tx = (track_r.left + tw * ratio).clamp(min_x, max_x);
    // Crisp WinUI 3 circular white thumb with subtle shadow ring
    r.fill_circle(
        tx,
        cy + 0.5,
        thumb_r + 1.2,
        crate::config::theme::Color::from_rgba(0, 0, 0, 0.25 * alpha),
    );
    r.fill_circle(
        tx,
        cy,
        thumb_r,
        crate::config::theme::Color::from_rgba(255, 255, 255, alpha),
    );
}

fn render_tab_control_center(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    c: D2D_RECT_F,
    alpha: f32,
    hits: &mut Vec<HitBox>,
) {
    let fg = ctx.palette.text_primary.with_alpha(alpha);
    let dim = ctx.palette.text_secondary.with_alpha(alpha);
    let surf = ctx.palette.surface.with_alpha(ctx.palette.surface.a * alpha);
    let surf_hov = ctx
        .palette
        .surface_hover
        .with_alpha(ctx.palette.surface_hover.a * alpha);
    let border = ctx.palette.border.with_alpha(ctx.palette.border.a * alpha);
    let accent = ctx.palette.accent.with_alpha(alpha);
    let accent_fg = ctx.palette.accent_text.with_alpha(alpha);
    let is_dark = ctx.cfg.color_mode == crate::config::theme::ColorMode::Dark;
    let track_bg = if is_dark {
        crate::config::theme::Color::from_rgba(255, 255, 255, 0.16 * alpha)
    } else {
        crate::config::theme::Color::from_rgba(0, 0, 0, 0.14 * alpha)
    };
    let icon_badge_bg = if is_dark {
        crate::config::theme::Color::from_rgba(255, 255, 255, 0.08 * alpha)
    } else {
        crate::config::theme::Color::from_rgba(0, 0, 0, 0.06 * alpha)
    };

    let w = c.right - c.left;
    let h = c.bottom - c.top;
    let section = ctx.qc_section % 5;

    // ── TOP 5-TAB WINUI 3 SELECTORBAR (Zero scrolling, 1-click access to everything!) ──
    let bar_h = 28.0;
    let bar_r = rect(c.left, c.top, w, bar_h);
    r.fill_rounded_rect(bar_r, 8.0, surf);
    r.stroke_rounded_rect(bar_r, 8.0, 1.0, border);
    let sec_labels = [
        ctx.i18n.t("qc_tab_quick"),
        ctx.i18n.t("qc_tab_clipboard"),
        ctx.i18n.t("qc_tab_ping"),
        ctx.i18n.t("qc_tab_timer"),
        ctx.i18n.t("qc_tab_color"),
    ];
    let slot_w = (w - 6.0) / 5.0;
    for (i, lbl) in sec_labels.iter().enumerate() {
        let ir = rect(c.left + 3.0 + i as f32 * slot_w, c.top + 3.0, slot_w, bar_h - 6.0);
        let active = i == section;
        let hov = is_hovered(ctx.hover_pos, ir);
        if active {
            r.fill_rounded_rect(ir, 6.0, surf_hov);
            let pw = 16.0;
            r.fill_rounded_rect(
                rect(ir.left + (slot_w - pw) * 0.5, ir.bottom - 2.5, pw, 2.5),
                1.25,
                accent,
            );
        } else if hov {
            r.fill_rounded_rect(ir, 6.0, surf_hov.mul_alpha(0.65));
        }
        r.draw_text(
            lbl,
            rect(ir.left, ir.top - 1.0, slot_w, ir.bottom - ir.top),
            if active { TextStyle::BodyMedium } else { TextStyle::Caption },
            if active || hov { fg } else { dim },
            TextAlign::Center,
            true,
        );
        hits.push(HitBox {
            rect: ir,
            action: UiAction::QuickSetSection(i),
        });
    }

    let body = rect(c.left, bar_r.bottom + 8.0, w, (h - bar_h - 8.0).max(96.0));
    if section > 0 {
        render_control_center_tool_body(r, ctx, body, section - 1, alpha, hits);
        return;
    }

    let bh = body.bottom - body.top;
    let col_gap = 10.0;
    let left_w = ((w - col_gap) * 0.45).clamp(170.0, 268.0);
    let right_x = body.left + left_w + col_gap;
    let right_w = (body.right - right_x).max(170.0);

    let audio = ctx.plugins.audio.snapshot();
    let qc = ctx.quick_controls;

    // ── LEFT COLUMN: Volume Card + Brightness Card (cleanly balanced, zero scroll) ──
    let vol_h = (bh * 0.55).clamp(74.0, 92.0);
    let vol_card = rect(body.left, body.top, left_w, vol_h);
    r.fill_rounded_rect(vol_card, 10.0, surf);
    r.stroke_rounded_rect(vol_card, 10.0, 1.0, border);

    // Volume Header
    let ic_cx = vol_card.left + 19.0;
    let ic_cy = vol_card.top + 17.0;
    r.fill_circle(ic_cx, ic_cy, 11.0, icon_badge_bg);
    icons::draw_volume_animated(r, ic_cx, ic_cy, 12.5, ctx.anim.vol_mute_anim.value, fg);
    r.draw_text(
        ctx.i18n.t("qc_volume"),
        rect(vol_card.left + 36.0, vol_card.top + 7.0, left_w - 82.0, 20.0),
        TextStyle::BodyMedium,
        fg,
        TextAlign::Left,
        true,
    );
    let vol_pct = if audio.master_muted {
        "0%".to_string()
    } else {
        format!("{}%", (audio.master_volume * 100.0).round() as u32)
    };
    r.draw_text(
        &vol_pct,
        rect(vol_card.right - 46.0, vol_card.top + 7.0, 36.0, 20.0),
        TextStyle::Caption,
        dim,
        TextAlign::Right,
        true,
    );

    // Volume Slider
    let sl_left = vol_card.left + 12.0;
    let sl_w = (left_w - 24.0).max(40.0);
    let vol_track = rect(sl_left, vol_card.top + 36.0, sl_w, 4.0);
    draw_winui3_slider(
        r,
        vol_track,
        if audio.master_muted { 0.0 } else { audio.master_volume },
        accent,
        track_bg,
        6.0,
        alpha,
    );
    hits.push(HitBox {
        rect: rect(sl_left - 4.0, vol_card.top + 26.0, sl_w + 8.0, 22.0),
        action: UiAction::AudioSetVolume {
            left: sl_left,
            width: sl_w,
        },
    });

    // Bottom row inside Volume Card: Output Device Dropdown Pill + Animated Mute Button
    let mix_s = 22.0;
    let dev_y = vol_card.bottom - mix_s - 6.0;
    let mix_r = rect(vol_card.right - 10.0 - mix_s, dev_y, mix_s, mix_s);
    let mix_hov = is_hovered(ctx.hover_pos, mix_r);
    let vol_mute_t = ctx.anim.vol_mute_anim.value.clamp(0.0, 1.0);
    let mix_base = if mix_hov { surf_hov } else { icon_badge_bg };
    let mix_bg = mix_base.lerp(accent, vol_mute_t);
    let mix_fg = fg.lerp(accent_fg, vol_mute_t);
    r.fill_rounded_rect(mix_r, 6.0, mix_bg);
    icons::draw_volume_animated(
        r,
        (mix_r.left + mix_r.right) * 0.5,
        (mix_r.top + mix_r.bottom) * 0.5,
        12.0,
        vol_mute_t,
        mix_fg,
    );
    hits.push(HitBox {
        rect: mix_r,
        action: UiAction::AudioToggleMute,
    });

    let dev_pill = rect(
        vol_card.left + 10.0,
        dev_y,
        (mix_r.left - vol_card.left - 16.0).max(60.0),
        mix_s,
    );
    let dev_hov = is_hovered(ctx.hover_pos, dev_pill);
    r.fill_rounded_rect(
        dev_pill,
        6.0,
        if ctx.audio_dropdown_open || dev_hov {
            surf_hov
        } else {
            icon_badge_bg
        },
    );
    if ctx.audio_dropdown_open {
        r.stroke_rounded_rect(dev_pill, 6.0, 1.0, accent.with_alpha(0.65 * alpha));
    }
    let active_out_name = audio
        .outputs
        .iter()
        .find(|d| d.active)
        .or_else(|| audio.outputs.first())
        .map(|d| d.name.as_str())
        .unwrap_or("Ses çıkışı");
    r.draw_text(
        active_out_name,
        rect(
            dev_pill.left + 8.0,
            dev_pill.top,
            (dev_pill.right - dev_pill.left - 22.0).max(30.0),
            mix_s,
        ),
        TextStyle::Micro,
        if ctx.audio_dropdown_open || dev_hov { fg } else { dim },
        TextAlign::Left,
        true,
    );
    if ctx.audio_dropdown_open {
        icons::draw_chevron_up(
            r,
            dev_pill.right - 8.5,
            (dev_pill.top + dev_pill.bottom) * 0.5,
            7.5,
            accent,
        );
    } else {
        icons::draw_chevron_down(
            r,
            dev_pill.right - 8.5,
            (dev_pill.top + dev_pill.bottom) * 0.5,
            7.5,
            dim,
        );
    }
    hits.push(HitBox {
        rect: dev_pill,
        action: UiAction::AudioToggleDropdown,
    });

    // Brightness Card
    let bri_y = vol_card.bottom + 8.0;
    let bri_h = (body.bottom - bri_y).max(52.0);
    let bri_card = rect(body.left, bri_y, left_w, bri_h);
    r.fill_rounded_rect(bri_card, 10.0, surf);
    r.stroke_rounded_rect(bri_card, 10.0, 1.0, border);

    let bic_cx = bri_card.left + 19.0;
    let bic_cy = bri_card.top + 17.0;
    r.fill_circle(bic_cx, bic_cy, 11.0, icon_badge_bg);
    icons::draw_sun_small_icon(r, bic_cx, bic_cy, 12.5, fg);
    r.draw_text(
        ctx.i18n.t("qc_brightness"),
        rect(bri_card.left + 36.0, bri_card.top + 7.0, left_w - 82.0, 20.0),
        TextStyle::BodyMedium,
        fg,
        TextAlign::Left,
        true,
    );
    let bri_pct = format!("{}%", (qc.brightness * 100.0).round() as u32);
    r.draw_text(
        &bri_pct,
        rect(bri_card.right - 46.0, bri_card.top + 7.0, 36.0, 20.0),
        TextStyle::Caption,
        dim,
        TextAlign::Right,
        true,
    );

    let bri_track = rect(sl_left, bri_card.bottom - 16.0, sl_w, 4.0);
    draw_winui3_slider(r, bri_track, qc.brightness, accent, track_bg, 6.0, alpha);
    hits.push(HitBox {
        rect: rect(sl_left - 4.0, bri_card.bottom - 26.0, sl_w + 8.0, 24.0),
        action: UiAction::BrightnessSet {
            left: sl_left,
            width: sl_w,
        },
    });

    // ── RIGHT COLUMN: 3x2 Daily 1-Click Quick Action Tiles ──
    let cols = 3usize;
    let rows = 2usize;
    let tile_gap_x = 8.0;
    let tile_gap_y = 6.0;
    let tile_w = (right_w - tile_gap_x * (cols - 1) as f32) / cols as f32;
    let cell_h = (bh - tile_gap_y) / rows as f32;
    let box_h = (cell_h - 18.0).clamp(38.0, 56.0);

    #[derive(Clone, Copy)]
    enum TileIcon {
        Wifi,
        Bluetooth,
        Mic,
        Screenshot,
        ColorMode,
        Settings,
    }

    struct QcTile<'a> {
        label: &'a str,
        icon: TileIcon,
        active: bool,
        split: bool,
        primary_action: UiAction,
        split_action: Option<UiAction>,
    }

    let tiles: [QcTile<'_>; 6] = [
        QcTile {
            label: ctx.i18n.t("qc_wifi"),
            icon: TileIcon::Wifi,
            active: qc.wifi_on,
            split: true,
            primary_action: UiAction::QuickToggleWifi,
            split_action: Some(UiAction::QuickOpenMsSettings("ms-settings:network-wifi".into())),
        },
        QcTile {
            label: ctx.i18n.t("qc_bluetooth"),
            icon: TileIcon::Bluetooth,
            active: qc.bluetooth_on,
            split: true,
            primary_action: UiAction::QuickToggleBluetooth,
            split_action: Some(UiAction::QuickOpenMsSettings("ms-settings:bluetooth".into())),
        },
        QcTile {
            label: ctx.i18n.t("qc_mic"),
            icon: TileIcon::Mic,
            active: !audio.mic_muted,
            split: false,
            primary_action: UiAction::QuickToggleMicMute,
            split_action: None,
        },
        QcTile {
            label: ctx.i18n.t("qc_screenshot"),
            icon: TileIcon::Screenshot,
            active: false,
            split: false,
            primary_action: UiAction::ScreenshotRegion,
            split_action: None,
        },
        QcTile {
            label: if is_dark {
                ctx.i18n.t("qc_dark_mode")
            } else {
                ctx.i18n.t("qc_light_mode")
            },
            icon: TileIcon::ColorMode,
            active: is_dark,
            split: false,
            primary_action: UiAction::QuickToggleColorMode,
            split_action: None,
        },
        QcTile {
            label: ctx.i18n.t("qc_settings"),
            icon: TileIcon::Settings,
            active: false,
            split: false,
            primary_action: UiAction::OpenSettings,
            split_action: None,
        },
    ];

    for (idx, tile) in tiles.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let tx = right_x + col as f32 * (tile_w + tile_gap_x);
        let ty = body.top + row as f32 * (cell_h + tile_gap_y);
        let tile_r = rect(tx, ty, tile_w, box_h);
        let hov = is_hovered(ctx.hover_pos, tile_r);

        let mic_mute_t = ctx.anim.mic_mute_anim.value.clamp(0.0, 1.0);
        let theme_dark_t = ctx.anim.theme_dark_anim.value.clamp(0.0, 1.0);

        let (bg, ic_col, draw_border) = match tile.icon {
            TileIcon::Mic => {
                // Smoothly blend tile fill & icon color as mic_mute_t springs 0.0 (on) <-> 1.0 (muted)
                let on_bg = if hov { accent.with_alpha(0.90 * alpha) } else { accent };
                let off_bg = if hov { surf_hov } else { surf };
                (
                    on_bg.lerp(off_bg, mic_mute_t),
                    accent_fg.lerp(fg, mic_mute_t),
                    mic_mute_t > 0.5,
                )
            }
            TileIcon::ColorMode => {
                // Smoothly blend tile fill & icon color as theme_dark_t springs 0.0 (light) <-> 1.0 (dark)
                let dark_bg = if hov { accent.with_alpha(0.90 * alpha) } else { accent };
                let light_bg = if hov { surf_hov } else { surf };
                (
                    light_bg.lerp(dark_bg, theme_dark_t),
                    fg.lerp(accent_fg, theme_dark_t),
                    theme_dark_t < 0.5,
                )
            }
            _ => {
                let b = if tile.active {
                    if hov { accent.with_alpha(0.90 * alpha) } else { accent }
                } else if hov {
                    surf_hov
                } else {
                    surf
                };
                (b, if tile.active { accent_fg } else { fg }, !tile.active)
            }
        };
        r.fill_rounded_rect(tile_r, 9.0, bg);
        if draw_border {
            r.stroke_rounded_rect(tile_r, 9.0, 1.0, border);
        }

        let ic_cy = (tile_r.top + tile_r.bottom) * 0.5;
        let ic_cx = if tile.split {
            tile_r.left + tile_w * 0.32
        } else {
            (tile_r.left + tile_r.right) * 0.5
        };

        match tile.icon {
            TileIcon::Wifi => icons::draw_wifi_icon(r, ic_cx, ic_cy, 15.5, ic_col),
            TileIcon::Bluetooth => icons::draw_bluetooth_icon(r, ic_cx, ic_cy, 14.5, ic_col),
            TileIcon::Mic => icons::draw_mic_animated(r, ic_cx, ic_cy, 15.5, mic_mute_t, ic_col),
            TileIcon::Screenshot => icons::draw_crop_icon(r, ic_cx, ic_cy, 14.5, ic_col),
            TileIcon::ColorMode => {
                icons::draw_theme_animated(r, ic_cx, ic_cy, 15.5, theme_dark_t, ic_col)
            }
            TileIcon::Settings => icons::draw_settings_gear(r, ic_cx, ic_cy, 7.2, ic_col),
        }

        if tile.split {
            let split_x = tile_r.left + tile_w * 0.58;
            let div_col = if tile.active {
                accent_fg.with_alpha(0.18 * alpha)
            } else {
                border
            };
            r.draw_line(split_x, tile_r.top + 8.0, split_x, tile_r.bottom - 8.0, 1.0, div_col);
            icons::draw_chevron_right(r, split_x + (tile_r.right - split_x) * 0.5, ic_cy, 8.0, ic_col);

            hits.push(HitBox {
                rect: rect(tile_r.left, tile_r.top, split_x - tile_r.left, box_h),
                action: tile.primary_action.clone(),
            });
            if let Some(sa) = &tile.split_action {
                hits.push(HitBox {
                    rect: rect(split_x, tile_r.top, tile_r.right - split_x, box_h),
                    action: sa.clone(),
                });
            }
        } else {
            hits.push(HitBox {
                rect: tile_r,
                action: tile.primary_action.clone(),
            });
        }

        r.draw_text(
            tile.label,
            rect(tx - 2.0, tile_r.bottom + 2.0, tile_w + 4.0, 16.0),
            TextStyle::Micro,
            fg,
            TextAlign::Center,
            true,
        );
    }

    // ── FLOATING AUDIO OUTPUT DROPDOWN FLYOUT (drawn on top with hit priority) ──
    if ctx.audio_dropdown_open && !audio.outputs.is_empty() {
        let row_h = 24.0;
        let max_items = audio.outputs.len().min(4);
        let pop_h = max_items as f32 * row_h + 8.0;
        let pop_w = left_w;
        // Anchor cleanly below dev_pill; if tight, shift up so it stays fully inside body
        let pop_y = (dev_pill.bottom + 4.0).min(body.bottom - pop_h).max(body.top);
        let pop_r = rect(vol_card.left, pop_y, pop_w, pop_h);

        // Soft elevation shadow + solid elevated Fluent surface
        r.fill_rounded_rect(
            rect(pop_r.left - 2.0, pop_r.top + 3.0, pop_w + 4.0, pop_h + 3.0),
            10.0,
            crate::config::theme::Color::from_rgba(0, 0, 0, 0.36 * alpha),
        );
        let flyout_bg = if is_dark {
            crate::config::theme::Color::from_rgba(34, 38, 46, 0.98 * alpha)
        } else {
            crate::config::theme::Color::from_rgba(252, 253, 255, 0.98 * alpha)
        };
        r.fill_rounded_rect(pop_r, 8.0, flyout_bg);
        r.stroke_rounded_rect(pop_r, 8.0, 1.0, border);

        // Mask all underlying hitboxes that overlap the open flyout (not just center-point containment)
        hits.retain(|hb| {
            !(hb.rect.left < pop_r.right
                && hb.rect.right > pop_r.left
                && hb.rect.top < pop_r.bottom
                && hb.rect.bottom > pop_r.top)
        });

        for (i, dev) in audio.outputs.iter().take(max_items).enumerate() {
            let ir = rect(pop_r.left + 4.0, pop_r.top + 4.0 + i as f32 * row_h, pop_w - 8.0, row_h - 1.0);
            let hov = is_hovered(ctx.hover_pos, ir);
            if dev.active || hov {
                r.fill_rounded_rect(
                    ir,
                    5.0,
                    if dev.active { surf_hov } else { surf_hov.mul_alpha(0.7) },
                );
            }
            if dev.active {
                r.fill_rounded_rect(
                    rect(ir.left + 1.0, ir.top + 5.0, 3.0, row_h - 11.0),
                    1.5,
                    accent,
                );
            }
            r.draw_text(
                &dev.name,
                rect(ir.left + 10.0, ir.top, (pop_w - 22.0).max(40.0), row_h - 1.0),
                if dev.active { TextStyle::Caption } else { TextStyle::Micro },
                if dev.active || hov { fg } else { dim },
                TextAlign::Left,
                true,
            );
            hits.push(HitBox {
                rect: ir,
                action: UiAction::AudioSelectOutput(dev.id.clone()),
            });
        }
    }
}

fn render_control_center_tool_body(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    body: D2D_RECT_F,
    tool: usize,
    alpha: f32,
    hits: &mut Vec<HitBox>,
) {
    let fg = ctx.palette.text_primary.mul_alpha(alpha);
    let dim = ctx.palette.text_secondary.mul_alpha(alpha);
    let surf = ctx.palette.surface.mul_alpha(alpha);
    let surf_hov = ctx.palette.surface_hover.mul_alpha(alpha);
    let border = ctx.palette.border.mul_alpha(alpha);
    let accent = ctx.palette.accent.with_alpha(alpha);
    let accent_fg = ctx.palette.accent_text.with_alpha(alpha);
    let bw = body.right - body.left;
    let bh = body.bottom - body.top;

    match tool {
        // 0: Pano (Clipboard History)
        0 => {
            let clip = ctx.plugins.clipboard.snapshot();
            let clr_r = rect(body.right - 68.0, body.top, 68.0, 22.0);
            let clr_hov = is_hovered(ctx.hover_pos, clr_r);
            r.fill_rounded_rect(clr_r, 6.0, if clr_hov { surf_hov } else { surf });
            r.stroke_rounded_rect(clr_r, 6.0, 1.0, border);
            r.draw_text("Temizle", clr_r, TextStyle::Micro, fg, TextAlign::Center, true);
            hits.push(HitBox {
                rect: clr_r,
                action: UiAction::ClipboardClear,
            });
            r.draw_text(
                &format!("Son {} öğe — tıklayarak kopyala", clip.items.len()),
                rect(body.left + 2.0, body.top, (bw - 76.0).max(80.0), 22.0),
                TextStyle::Micro,
                dim,
                TextAlign::Left,
                true,
            );

            if clip.items.is_empty() {
                r.draw_text(
                    "Pano geçmişi boş",
                    rect(body.left, body.top + 26.0, bw, bh - 26.0),
                    TextStyle::Caption,
                    dim,
                    TextAlign::Center,
                    true,
                );
            } else {
                let row_h = ((bh - 28.0) / 4.0).clamp(24.0, 31.0);
                for (i, item) in clip.items.iter().take(4).enumerate() {
                    let rr = rect(body.left, body.top + 26.0 + i as f32 * (row_h + 3.0), bw, row_h);
                    if rr.bottom > body.bottom + 2.0 {
                        break;
                    }
                    let hov = is_hovered(ctx.hover_pos, rr);
                    let just_copied = clip.copied_id == Some(item.id);
                    r.fill_rounded_rect(rr, 7.0, if hov { surf_hov } else { surf });
                    r.stroke_rounded_rect(rr, 7.0, 1.0, if just_copied { accent } else { border });
                    r.draw_text(
                        &item.preview,
                        rect(rr.left + 10.0, rr.top, (bw - 76.0).max(60.0), row_h),
                        TextStyle::Caption,
                        fg,
                        TextAlign::Left,
                        true,
                    );
                    let right_lbl = if just_copied { "Kopyalandı" } else { item.time_label.as_str() };
                    r.draw_text(
                        right_lbl,
                        rect(rr.right - 64.0, rr.top, 56.0, row_h),
                        TextStyle::Micro,
                        if just_copied { accent } else { dim },
                        TextAlign::Right,
                        true,
                    );
                    hits.push(HitBox {
                        rect: rr,
                        action: UiAction::ClipboardCopy(item.id),
                    });
                }
            }
        }

        // 1: Ping (Live ICMP Monitor)
        1 => {
            let ping = ctx.plugins.ping.snapshot();
            // Target selector pills + Play/Pause
            let mut px = body.left;
            for (tid, tlbl, _) in crate::providers::ping::PING_TARGETS {
                let tw = 74.0;
                let tr = rect(px, body.top, tw, 24.0);
                let act = ping.target_id == tid;
                let hov = is_hovered(ctx.hover_pos, tr);
                r.fill_rounded_rect(tr, 6.0, if act { accent } else if hov { surf_hov } else { surf });
                if !act {
                    r.stroke_rounded_rect(tr, 6.0, 1.0, border);
                }
                r.draw_text(
                    tlbl,
                    tr,
                    TextStyle::Micro,
                    if act { accent_fg } else { fg },
                    TextAlign::Center,
                    true,
                );
                hits.push(HitBox {
                    rect: tr,
                    action: UiAction::PingSetTarget(tid.to_string()),
                });
                px += tw + 6.0;
            }
            let run_r = rect(body.right - 78.0, body.top, 78.0, 24.0);
            let run_hov = is_hovered(ctx.hover_pos, run_r);
            r.fill_rounded_rect(run_r, 6.0, if run_hov { surf_hov } else { surf });
            r.stroke_rounded_rect(run_r, 6.0, 1.0, border);
            r.draw_text(
                if ping.running { "Duraklat" } else { "Başlat" },
                run_r,
                TextStyle::Micro,
                fg,
                TextAlign::Center,
                true,
            );
            hits.push(HitBox {
                rect: run_r,
                action: UiAction::PingToggleRun,
            });

            // Stats card + sparkline
            let card = rect(body.left, body.top + 32.0, bw, (bh - 32.0).max(60.0));
            r.fill_rounded_rect(card, 10.0, surf);
            r.stroke_rounded_rect(card, 10.0, 1.0, border);

            let ms_val = ping.current_ms.unwrap_or(0);
            let ms_col = if ping.current_ms.is_none() {
                dim
            } else if ms_val < 45 {
                ctx.palette.success.with_alpha(alpha)
            } else if ms_val < 95 {
                ctx.palette.warning.with_alpha(alpha)
            } else {
                ctx.palette.danger.with_alpha(alpha)
            };
            let ms_text = ping
                .current_ms
                .map(|m| format!("{m} ms"))
                .unwrap_or_else(|| "— ms".to_string());
            r.draw_text(
                &ms_text,
                rect(card.left + 14.0, card.top + 10.0, 130.0, 32.0),
                TextStyle::MetricValue,
                ms_col,
                TextAlign::Left,
                true,
            );
            let meta = format!(
                "Ort {} ms  ·  Jitter {} ms  ·  Kayıp {:.0}%",
                ping.avg_ms, ping.jitter_ms, ping.loss_pct
            );
            r.draw_text(
                &meta,
                rect(card.left + 14.0, card.bottom - 24.0, (bw - 28.0).max(120.0), 16.0),
                TextStyle::Micro,
                dim,
                TextAlign::Left,
                true,
            );

            // Sparkline on right half
            let sp = rect(card.left + 150.0, card.top + 12.0, (bw - 166.0).max(80.0), (card.bottom - card.top - 40.0).max(24.0));
            if ping.history.len() >= 2 {
                let max_v = ping.history.iter().copied().fold(40.0_f32, f32::max);
                let step = (sp.right - sp.left) / (ping.history.len() - 1) as f32;
                for i in 0..ping.history.len() - 1 {
                    let x0 = sp.left + i as f32 * step;
                    let x1 = sp.left + (i + 1) as f32 * step;
                    let y0 = sp.bottom - (ping.history[i] / max_v).clamp(0.0, 1.0) * (sp.bottom - sp.top);
                    let y1 = sp.bottom - (ping.history[i + 1] / max_v).clamp(0.0, 1.0) * (sp.bottom - sp.top);
                    r.draw_line(x0, y0, x1, y1, 1.8, ms_col);
                }
            }
        }

        // 2: Sayaç (Timer & Stopwatch)
        2 => {
            let tm = ctx.plugins.timer.snapshot();
            let is_sw = tm.mode == crate::providers::timer::TimerMode::Stopwatch;
            let card = rect(body.left, body.top, bw, bh);
            r.fill_rounded_rect(card, 10.0, surf);
            r.stroke_rounded_rect(card, 10.0, 1.0, border);

            // Left: Big clock + mode toggle
            r.draw_text(
                &tm.display_text,
                rect(card.left + 16.0, card.top + 14.0, 180.0, 42.0),
                TextStyle::MetricValue,
                if tm.finished { accent } else { fg },
                TextAlign::Left,
                true,
            );
            let mode_r = rect(card.left + 16.0, card.bottom - 34.0, 118.0, 24.0);
            let mode_hov = is_hovered(ctx.hover_pos, mode_r);
            r.fill_rounded_rect(mode_r, 6.0, if mode_hov { surf_hov } else { ctx.palette.background.mul_alpha(0.55 * alpha) });
            r.stroke_rounded_rect(mode_r, 6.0, 1.0, border);
            r.draw_text(
                if is_sw { "Kronometre" } else { "Geri Sayım" },
                mode_r,
                TextStyle::Micro,
                fg,
                TextAlign::Center,
                true,
            );
            hits.push(HitBox {
                rect: mode_r,
                action: UiAction::TimerSetMode(!is_sw),
            });

            // Right: Preset pills (5 / 15 / 25 / 45 dk) + Start/Pause & Reset
            let rx = (card.right - 220.0).max(card.left + 190.0);
            let rw = (card.right - 14.0 - rx).max(120.0);
            if !is_sw {
                let presets = [5u32, 15, 25, 45];
                let pw = (rw - 12.0) / 4.0;
                for (i, m) in presets.iter().enumerate() {
                    let pr = rect(rx + i as f32 * (pw + 4.0), card.top + 16.0, pw, 26.0);
                    let act = tm.preset_mins == *m;
                    let hov = is_hovered(ctx.hover_pos, pr);
                    r.fill_rounded_rect(
                        pr,
                        6.0,
                        if act { accent } else if hov { surf_hov } else { ctx.palette.background.mul_alpha(0.55 * alpha) },
                    );
                    r.draw_text(
                        &format!("{m}dk"),
                        pr,
                        TextStyle::Micro,
                        if act { accent_fg } else { fg },
                        TextAlign::Center,
                        true,
                    );
                    hits.push(HitBox {
                        rect: pr,
                        action: UiAction::TimerPreset(*m),
                    });
                }
            }
            let act_y = card.bottom - 36.0;
            let start_w = (rw - 6.0) * 0.62;
            let start_r = rect(rx, act_y, start_w, 28.0);
            let start_hov = is_hovered(ctx.hover_pos, start_r);
            r.fill_rounded_rect(
                start_r,
                7.0,
                if start_hov { accent.with_alpha(0.88 * alpha) } else { accent },
            );
            r.draw_text(
                if tm.running { "Duraklat" } else { "Başlat" },
                start_r,
                TextStyle::Caption,
                accent_fg,
                TextAlign::Center,
                true,
            );
            hits.push(HitBox {
                rect: start_r,
                action: UiAction::TimerToggleRun,
            });

            let reset_r = rect(start_r.right + 6.0, act_y, rw - start_w - 6.0, 28.0);
            let reset_hov = is_hovered(ctx.hover_pos, reset_r);
            r.fill_rounded_rect(
                reset_r,
                7.0,
                if reset_hov { surf_hov } else { ctx.palette.background.mul_alpha(0.55 * alpha) },
            );
            r.stroke_rounded_rect(reset_r, 7.0, 1.0, border);
            r.draw_text("Sıfırla", reset_r, TextStyle::Caption, fg, TextAlign::Center, true);
            hits.push(HitBox {
                rect: reset_r,
                action: UiAction::TimerReset,
            });
        }

        // 3: Renk (Screen Color Picker)
        _ => {
            let cp = ctx.plugins.colorpicker.snapshot();
            let card = rect(body.left, body.top, bw, bh);
            r.fill_rounded_rect(card, 10.0, surf);
            r.stroke_rounded_rect(card, 10.0, 1.0, border);

            let sw_s = 56.0;
            let sw_r = rect(card.left + 14.0, card.top + 14.0, sw_s, sw_s);
            let cur_col = cp
                .current
                .as_ref()
                .map(|c| crate::config::theme::Color::from_rgb(c.r, c.g, c.b).with_alpha(alpha))
                .unwrap_or(accent);
            r.fill_rounded_rect(sw_r, 10.0, cur_col);
            r.stroke_rounded_rect(sw_r, 10.0, 1.0, border);

            let pick_r = rect(card.left + 14.0, sw_r.bottom + 8.0, 108.0, 26.0);
            let pick_hov = is_hovered(ctx.hover_pos, pick_r);
            r.fill_rounded_rect(
                pick_r,
                7.0,
                if pick_hov { accent.with_alpha(0.88 * alpha) } else { accent },
            );
            r.draw_text("Ekrandan Seç", pick_r, TextStyle::Caption, accent_fg, TextAlign::Center, true);
            hits.push(HitBox {
                rect: pick_r,
                action: UiAction::PickScreenColor,
            });

            let rx = sw_r.right + 16.0;
            let rw = (card.right - 14.0 - rx).max(120.0);
            if let Some(cur) = &cp.current {
                let hex_r = rect(rx, card.top + 14.0, (rw * 0.44).max(76.0), 26.0);
                let hex_hov = is_hovered(ctx.hover_pos, hex_r);
                r.fill_rounded_rect(hex_r, 6.0, if hex_hov { surf_hov } else { ctx.palette.background.mul_alpha(0.55 * alpha) });
                r.stroke_rounded_rect(hex_r, 6.0, 1.0, border);
                r.draw_text(&cur.hex, hex_r, TextStyle::Caption, fg, TextAlign::Center, true);
                hits.push(HitBox {
                    rect: hex_r,
                    action: UiAction::ColorCopyHex,
                });

                let rgb_r = rect(hex_r.right + 6.0, card.top + 14.0, (card.right - 14.0 - hex_r.right - 6.0).max(80.0), 26.0);
                let rgb_hov = is_hovered(ctx.hover_pos, rgb_r);
                r.fill_rounded_rect(rgb_r, 6.0, if rgb_hov { surf_hov } else { ctx.palette.background.mul_alpha(0.55 * alpha) });
                r.stroke_rounded_rect(rgb_r, 6.0, 1.0, border);
                r.draw_text(&cur.rgb_css, rgb_r, TextStyle::Micro, dim, TextAlign::Center, true);
                hits.push(HitBox {
                    rect: rgb_r,
                    action: UiAction::ColorCopyRgb,
                });
            } else {
                r.draw_text(
                    "Ekrandan herhangi bir renk seçin",
                    rect(rx, card.top + 16.0, rw, 22.0),
                    TextStyle::Caption,
                    dim,
                    TextAlign::Left,
                    true,
                );
            }

            // Recent 6 color swatches
            let hy = card.top + 52.0;
            for (i, item) in cp.history.iter().take(6).enumerate() {
                let cx = rx + 10.0 + i as f32 * 26.0;
                let ccol = crate::config::theme::Color::from_rgb(item.r, item.g, item.b).with_alpha(alpha);
                r.fill_circle(cx, hy + 10.0, 9.0, ccol);
                r.stroke_circle(cx, hy + 10.0, 9.0, 1.0, border);
                hits.push(HitBox {
                    rect: rect(cx - 10.0, hy, 20.0, 20.0),
                    action: UiAction::ColorSelectHistory(i),
                });
            }
            if !cp.copied_label.is_empty() {
                r.draw_text(
                    &cp.copied_label,
                    rect(pick_r.right + 12.0, pick_r.top, (card.right - pick_r.right - 26.0).max(60.0), 26.0),
                    TextStyle::Micro,
                    accent,
                    TextAlign::Right,
                    true,
                );
            }
        }
    }
}

fn render_media_winui3_view(
    r: &D2DRenderer,
    ctx: &ViewContext<'_>,
    c: D2D_RECT_F,
    alpha: f32,
    hits: &mut Vec<HitBox>,
) {
    let fg = ctx.palette.text_primary.with_alpha(alpha);
    let dim = ctx.palette.text_secondary.with_alpha(alpha);
    let surf = ctx.palette.surface.with_alpha(ctx.palette.surface.a * alpha);
    let surf_hov = ctx
        .palette
        .surface_hover
        .with_alpha(ctx.palette.surface_hover.a * alpha);
    let is_dark = ctx.cfg.color_mode == crate::config::theme::ColorMode::Dark;
    let track_bg = if is_dark {
        crate::config::theme::Color::from_rgba(255, 255, 255, 0.16 * alpha)
    } else {
        crate::config::theme::Color::from_rgba(0, 0, 0, 0.14 * alpha)
    };

    // Dynamic album-art accent (warm coral/rose/blue matching album art, fallback to Fluent accent)
    let art_accent = if let Some(dom) = ctx.media_art_color {
        let (_, _, a) = crate::config::theme::Color::media_art_palette(dom, is_dark);
        a.with_alpha(alpha)
    } else {
        ctx.palette.accent.with_alpha(alpha)
    };
    let art_accent_fg = if art_accent.luminance() > 0.42 {
        crate::config::theme::Color::from_rgba(16, 18, 22, alpha)
    } else {
        crate::config::theme::Color::from_rgba(250, 252, 255, alpha)
    };

    let w = c.right - c.left;
    let h = c.bottom - c.top;
    let has_lines = ctx.lyrics.status == crate::providers::lyrics::LyricsStatus::Ready
        && !ctx.lyrics.lines.is_empty();

    // Adaptive proportional geometry: when no lyrics exist, hide the lyrics zone
    // and proportionally scale up + vertically center the media controls cleanly.
    let (art_s, play_d, nav_s, ctrl_w, bar_gap, bar_h, thumb_h) = if has_lines {
        (
            82.0_f32.min((h * 0.44).max(64.0)),
            44.0_f32,
            32.0_f32,
            148.0_f32.min((w * 0.34).max(122.0)),
            24.0_f32,
            3.5_f32,
            14.0_f32,
        )
    } else {
        (
            104.0_f32.min((h * 0.56).max(82.0)),
            52.0_f32,
            36.0_f32,
            168.0_f32.min((w * 0.36).max(136.0)),
            28.0_f32,
            4.0_f32,
            16.0_f32,
        )
    };
    let top_y = if has_lines {
        c.top + 8.0
    } else {
        let total_h = art_s + bar_gap + bar_h + 12.0 + 18.0;
        c.top + ((h - total_h) * 0.46).max(6.0)
    };

    // ── UPPER ROW: Art + Info/Badges + Transport & Inline Volume ──
    let art_r = rect(c.left, top_y, art_s, art_s);
    if let Some(bmp) = ctx.media_thumb {
        r.draw_bitmap_rounded(bmp, art_r, if has_lines { 14.0 } else { 16.0 });
    } else {
        r.fill_rounded_rect(art_r, if has_lines { 14.0 } else { 16.0 }, surf);
        icons::draw_tab_icon(
            r,
            IslandTab::Media,
            (art_r.left + art_r.right) * 0.5,
            (art_r.top + art_r.bottom) * 0.5,
            if has_lines { 26.0 } else { 32.0 },
            dim,
        );
    }

    // Bottom-right overlapping equalizer badge
    let badge_s = if has_lines { 24.0 } else { 26.0 };
    let badge_r = rect(
        art_r.right - badge_s + 4.0,
        art_r.bottom - badge_s + 4.0,
        badge_s,
        badge_s,
    );
    r.fill_rounded_rect(badge_r, 8.0, art_accent);
    icons::draw_equalizer(
        r,
        badge_r.left + (badge_s - 11.0) * 0.5,
        (badge_r.top + badge_r.bottom) * 0.5,
        ctx.anim.eq_phase,
        ctx.media.is_playing,
        art_accent_fg,
    );

    // Right-side Transport Controls + Inline Volume Slider
    let ctrl_x = c.right - ctrl_w;
    let play_cx = ctrl_x + ctrl_w * 0.5;
    let play_cy = art_r.top + if has_lines { 26.0 } else { 32.0 };
    let play_r = rect(play_cx - play_d * 0.5, play_cy - play_d * 0.5, play_d, play_d);
    let play_hov = is_hovered(ctx.hover_pos, play_r);
    r.fill_circle(
        play_cx,
        play_cy,
        play_d * 0.5,
        if play_hov {
            art_accent.with_alpha(0.88 * alpha)
        } else {
            art_accent
        },
    );
    if ctx.media.is_playing {
        icons::draw_pause(r, play_cx, play_cy, if has_lines { 15.0 } else { 17.5 }, art_accent_fg);
    } else {
        icons::draw_play(r, play_cx + 1.5, play_cy, if has_lines { 16.0 } else { 18.5 }, art_accent_fg);
    }
    hits.push(HitBox {
        rect: play_r,
        action: UiAction::MediaPlayPause,
    });

    // Prev & Next double-chevron buttons flanking Play/Pause
    let nav_gap = if has_lines { 6.0 } else { 8.0 };
    let prev_r = rect(play_r.left - nav_s - nav_gap, play_cy - nav_s * 0.5, nav_s, nav_s);
    let next_r = rect(play_r.right + nav_gap, play_cy - nav_s * 0.5, nav_s, nav_s);
    if is_hovered(ctx.hover_pos, prev_r) {
        r.fill_rounded_rect(prev_r, 8.0, surf_hov);
    }
    if is_hovered(ctx.hover_pos, next_r) {
        r.fill_rounded_rect(next_r, 8.0, surf_hov);
    }
    let nav_ic = if has_lines { 16.0 } else { 18.0 };
    icons::draw_double_prev(r, (prev_r.left + prev_r.right) * 0.5, play_cy, nav_ic, fg);
    icons::draw_double_next(r, (next_r.left + next_r.right) * 0.5, play_cy, nav_ic, fg);
    hits.push(HitBox {
        rect: prev_r,
        action: UiAction::MediaPrev,
    });
    hits.push(HitBox {
        rect: next_r,
        action: UiAction::MediaNext,
    });

    // Inline Volume Slider aligned with the bottom source/status pills
    let audio = ctx.plugins.audio.snapshot();
    let vol_y = art_r.bottom - if has_lines { 14.0 } else { 16.0 };
    let mute_r = rect(ctrl_x, vol_y - 9.0, 20.0, 18.0);
    if is_hovered(ctx.hover_pos, mute_r) {
        r.fill_rounded_rect(mute_r, 5.0, surf_hov);
    }
    icons::draw_volume_animated(
        r,
        ctrl_x + 10.0,
        vol_y,
        if has_lines { 12.5 } else { 13.5 },
        ctx.anim.vol_mute_anim.value,
        dim,
    );
    hits.push(HitBox {
        rect: mute_r,
        action: UiAction::AudioToggleMute,
    });

    let mvol_left = ctrl_x + 26.0;
    let mvol_w = (c.right - mvol_left - 4.0).max(50.0);
    draw_winui3_slider(
        r,
        rect(mvol_left, vol_y - 1.9, mvol_w, if has_lines { 3.6 } else { 4.0 }),
        if audio.master_muted { 0.0 } else { audio.master_volume },
        art_accent,
        track_bg,
        if has_lines { 5.5 } else { 6.2 },
        alpha,
    );
    hits.push(HitBox {
        rect: rect(mvol_left - 4.0, vol_y - 10.0, mvol_w + 8.0, 20.0),
        action: UiAction::AudioSetVolume {
            left: mvol_left,
            width: mvol_w,
        },
    });

    // Center Column: Title + Art-Colored Artist + Source/Status Pills
    let info_x = art_r.right + if has_lines { 18.0 } else { 20.0 };
    let info_w = (prev_r.left - info_x - 12.0).max(80.0);
    let title = if ctx.media.title.is_empty() {
        ctx.i18n.t("media_idle")
    } else {
        ctx.media.title.as_str()
    };
    r.draw_text(
        title,
        rect(
            info_x,
            art_r.top + if has_lines { 5.0 } else { 10.0 },
            info_w,
            if has_lines { 24.0 } else { 28.0 },
        ),
        TextStyle::Title,
        fg,
        TextAlign::Left,
        true,
    );
    if !ctx.media.artist.is_empty() {
        r.draw_text(
            &ctx.media.artist,
            rect(
                info_x,
                art_r.top + if has_lines { 33.0 } else { 42.0 },
                info_w,
                if has_lines { 18.0 } else { 22.0 },
            ),
            if has_lines { TextStyle::BodyMedium } else { TextStyle::Subtitle },
            art_accent,
            TextAlign::Left,
            true,
        );
    }

    // Compact Source + Status pills (aligned flush near art bottom)
    let pill_h = if has_lines { 21.0 } else { 23.0 };
    let pill_y = art_r.bottom - pill_h - if has_lines { 3.0 } else { 5.0 };
    let mut px = info_x;
    if !ctx.media.source_app.is_empty() {
        let src_w = ((ctx.media.source_app.chars().count() as f32 * 6.6) + 18.0).clamp(46.0, 96.0);
        if px + src_w <= info_x + info_w {
            let sr = rect(px, pill_y, src_w, pill_h);
            r.fill_rounded_rect(sr, 7.0, surf);
            r.draw_text(
                &ctx.media.source_app,
                sr,
                if has_lines { TextStyle::Micro } else { TextStyle::Caption },
                fg,
                TextAlign::Center,
                true,
            );
            px += src_w + 7.0;
        }
    }
    let st_label = if ctx.media.is_playing {
        ctx.i18n.t("media_playing")
    } else {
        ctx.i18n.t("media_paused")
    };
    let st_w = ((st_label.chars().count() as f32 * 6.4) + 18.0).clamp(58.0, 102.0);
    if px + st_w <= info_x + info_w {
        let str_r = rect(px, pill_y, st_w, pill_h);
        r.fill_rounded_rect(str_r, 7.0, art_accent.with_alpha(0.16 * alpha));
        r.draw_text(
            st_label,
            str_r,
            if has_lines { TextStyle::Micro } else { TextStyle::Caption },
            art_accent,
            TextAlign::Center,
            true,
        );
    }

    // ── MIDDLE ROW: Full-Width Seek Bar with Vertical White Pill Thumb ──
    let live_pos = ctx.media.live_position_secs();
    let bar_y = art_r.bottom + bar_gap;
    let ratio = if ctx.media.duration_secs > 0.5 {
        (live_pos / ctx.media.duration_secs).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    r.fill_rounded_rect(rect(c.left, bar_y, w, bar_h), bar_h * 0.5, track_bg);
    if ratio > 0.002 {
        r.fill_rounded_rect(
            rect(c.left, bar_y, (w * ratio).max(3.0), bar_h),
            bar_h * 0.5,
            art_accent,
        );
    }
    let thumb_w = if has_lines { 3.5 } else { 4.0 };
    let thumb_min = c.left + 2.0;
    let thumb_max = (c.right - 2.0).max(thumb_min);
    let thumb_x = (c.left + w * ratio).clamp(thumb_min, thumb_max);
    r.fill_rounded_rect(
        rect(thumb_x - thumb_w * 0.5, bar_y + bar_h * 0.5 - thumb_h * 0.5, thumb_w, thumb_h),
        thumb_w * 0.5,
        crate::config::theme::Color::from_rgba(255, 255, 255, alpha),
    );
    hits.push(HitBox {
        rect: rect(c.left, bar_y - 10.0, w, 24.0),
        action: UiAction::MediaSeekBar {
            left: c.left,
            width: w,
        },
    });

    // Elapsed (left) & Remaining "-MM:SS" (right)
    let time_y = bar_y + if has_lines { 12.0 } else { 14.0 };
    let time_style = if has_lines { TextStyle::Micro } else { TextStyle::Caption };
    r.draw_text(
        &format_time(live_pos),
        rect(c.left, time_y, 76.0, 18.0),
        time_style,
        dim,
        TextAlign::Left,
        true,
    );
    let rem_secs = (ctx.media.duration_secs - live_pos).max(0.0);
    let rem_str = if ctx.media.duration_secs > 0.5 {
        format!("-{}", format_time(rem_secs))
    } else {
        "--:--".to_string()
    };
    r.draw_text(
        &rem_str,
        rect(c.right - 76.0, time_y, 76.0, 18.0),
        time_style,
        dim,
        TextAlign::Right,
        true,
    );

    // ── BOTTOM STAGE: Only visible when synced lyrics are actually available ──
    if !has_lines {
        return;
    }

    let avail_top = time_y + 18.0;
    let avail_h = (c.bottom - avail_top).max(46.0);
    let row_h = 27.0_f32;
    let stage_h = (row_h * 2.0).min(avail_h);
    let stage_y = avail_top + (avail_h - stage_h) * 0.5;
    let stage = rect(c.left + 8.0, stage_y, (w - 16.0).max(80.0), stage_h);
    let lyr_hov = is_hovered(ctx.hover_pos, stage);
    if lyr_hov {
        r.fill_rounded_rect(
            rect(
                stage.left - 6.0,
                stage.top - 4.0,
                (stage.right - stage.left) + 12.0,
                stage_h + 8.0,
            ),
            8.0,
            surf.mul_alpha(0.7),
        );
    }

    let lines = &ctx.lyrics.lines;
    let active_idx = ctx.lyrics.active_index(live_pos).unwrap_or(0);
    let scroll_f = ctx.anim.lyrics_scroll.value;

    r.push_rect_clip(stage);
    for (i, line) in lines.iter().enumerate() {
        let delta = i as f32 - scroll_f;
        if delta < -0.95 || delta > 1.95 {
            continue;
        }
        let ly = stage.top + delta * row_h;
        if ly + row_h <= stage.top || ly >= stage.bottom {
            continue;
        }
        let is_active = i == active_idx;
        let focus_t = (1.0 - delta.abs()).clamp(0.0, 1.0);
        let line_alpha = if delta < -0.02 {
            alpha * (1.0 + delta).clamp(0.0, 1.0) * 0.55
        } else if delta > 1.0 {
            alpha * (2.0 - delta).clamp(0.0, 1.0) * 0.46
        } else {
            alpha * (0.46 + 0.54 * focus_t)
        };
        if line_alpha < 0.02 {
            continue;
        }
        let line_col = if is_active || focus_t > 0.65 {
            fg.with_alpha(line_alpha)
        } else {
            dim.with_alpha(line_alpha)
        };
        r.draw_text(
            &line.text,
            rect(stage.left, ly, stage.right - stage.left, row_h),
            if is_active || focus_t > 0.55 {
                TextStyle::Subtitle
            } else {
                TextStyle::Body
            },
            line_col,
            TextAlign::Center,
            true,
        );
    }
    r.pop_rect_clip();

    hits.push(HitBox {
        rect: stage,
        action: UiAction::MediaToggleLyrics,
    });
}

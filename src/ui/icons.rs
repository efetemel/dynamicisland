use crate::config::theme::Color;
use crate::providers::weather::WeatherCondition;
use crate::ui::d2d::{rect, D2DRenderer};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D_POINT_2F};

pub fn draw_play(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let half = size * 0.5;
    unsafe {
        if let Ok(geom) = r.d2d_factory.CreatePathGeometry() {
            if let Ok(sink) = geom.Open() {
                sink.BeginFigure(
                    D2D_POINT_2F {
                        x: cx - half * 0.65,
                        y: cy - half,
                    },
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                sink.AddLine(D2D_POINT_2F {
                    x: cx + half * 0.95,
                    y: cy,
                });
                sink.AddLine(D2D_POINT_2F {
                    x: cx - half * 0.65,
                    y: cy + half,
                });
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                r.set_brush(color);
                r.dc.FillGeometry(&geom, &r.brush, None);
            }
        }
    }
}

pub fn draw_pause(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let bar_w = (size * 0.28).max(2.5);
    let gap = size * 0.22;
    let h = size * 0.95;
    let y = cy - h * 0.5;
    r.fill_rounded_rect(rect(cx - gap * 0.5 - bar_w, y, bar_w, h), 1.5, color);
    r.fill_rounded_rect(rect(cx + gap * 0.5, y, bar_w, h), 1.5, color);
}

pub fn draw_next(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    draw_play(r, cx - size * 0.18, cy, size * 0.78, color);
    let bar_w = 2.2;
    r.fill_rounded_rect(
        rect(cx + size * 0.32, cy - size * 0.42, bar_w, size * 0.84),
        1.0,
        color,
    );
}

pub fn draw_prev(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let half = size * 0.42;
    let bar_w = 2.2;
    r.fill_rounded_rect(rect(cx - size * 0.45, cy - half, bar_w, half * 2.0), 1.0, color);
    unsafe {
        if let Ok(geom) = r.d2d_factory.CreatePathGeometry() {
            if let Ok(sink) = geom.Open() {
                sink.BeginFigure(
                    D2D_POINT_2F {
                        x: cx + size * 0.42,
                        y: cy - half,
                    },
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                sink.AddLine(D2D_POINT_2F {
                    x: cx - size * 0.18,
                    y: cy,
                });
                sink.AddLine(D2D_POINT_2F {
                    x: cx + size * 0.42,
                    y: cy + half,
                });
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                r.set_brush(color);
                r.dc.FillGeometry(&geom, &r.brush, None);
            }
        }
    }
}

pub fn draw_chevron_left(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let half = size * 0.45;
    r.draw_line(cx + half * 0.5, cy - half, cx - half * 0.5, cy, 1.7, color);
    r.draw_line(cx - half * 0.5, cy, cx + half * 0.5, cy + half, 1.7, color);
}

pub fn draw_chevron_right(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let half = size * 0.45;
    r.draw_line(cx - half * 0.5, cy - half, cx + half * 0.5, cy, 1.7, color);
    r.draw_line(cx + half * 0.5, cy, cx - half * 0.5, cy + half, 1.7, color);
}

pub fn draw_skip_back_10(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    // Clean geometric double-left rewind chevrons
    let h = size * 0.38;
    let w = size * 0.30;
    for offset in [-w * 0.65, w * 0.55] {
        let x = cx + offset;
        r.draw_line(x + w * 0.4, cy - h, x - w * 0.5, cy, 1.65, color);
        r.draw_line(x - w * 0.5, cy, x + w * 0.4, cy + h, 1.65, color);
    }
}

pub fn draw_skip_fwd_10(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    // Clean geometric double-right fast-forward chevrons
    let h = size * 0.38;
    let w = size * 0.30;
    for offset in [-w * 0.55, w * 0.65] {
        let x = cx + offset;
        r.draw_line(x - w * 0.4, cy - h, x + w * 0.5, cy, 1.65, color);
        r.draw_line(x + w * 0.5, cy, x - w * 0.4, cy + h, 1.65, color);
    }
}

pub fn draw_settings_gear(r: &D2DRenderer, cx: f32, cy: f32, radius: f32, color: Color) {
    r.stroke_circle(cx, cy, radius * 0.56, 1.5, color);
    r.fill_circle(cx, cy, radius * 0.18, color);
    for i in 0..8 {
        let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
        let x1 = cx + angle.cos() * radius * 0.68;
        let y1 = cy + angle.sin() * radius * 0.68;
        let x2 = cx + angle.cos() * radius * 0.96;
        let y2 = cy + angle.sin() * radius * 0.96;
        r.draw_line(x1, y1, x2, y2, 1.6, color);
    }
}

pub fn draw_equalizer(r: &D2DRenderer, x: f32, cy: f32, phase: f32, playing: bool, color: Color) {
    let heights = if playing {
        [
            4.5 + ((phase).sin() * 0.5 + 0.5) * 9.0,
            4.5 + ((phase + 2.1).sin() * 0.5 + 0.5) * 11.0,
            4.5 + ((phase + 4.2).sin() * 0.5 + 0.5) * 8.0,
        ]
    } else {
        [4.0, 6.0, 4.0]
    };
    for (i, h) in heights.iter().enumerate() {
        let bx = x + i as f32 * 4.5;
        r.fill_rounded_rect(rect(bx, cy - h * 0.5, 2.5, *h), 1.25, color);
    }
}

pub fn draw_weather_icon(
    r: &D2DRenderer,
    cx: f32,
    cy: f32,
    size: f32,
    cond: WeatherCondition,
    accent: Color,
    secondary: Color,
) {
    match cond {
        WeatherCondition::Clear => {
            let sun = Color::from_rgb(242, 186, 68);
            r.fill_circle(cx, cy, size * 0.28, sun);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                r.draw_line(
                    cx + a.cos() * size * 0.38,
                    cy + a.sin() * size * 0.38,
                    cx + a.cos() * size * 0.50,
                    cy + a.sin() * size * 0.50,
                    1.6,
                    sun,
                );
            }
        }
        WeatherCondition::PartlyCloudy => {
            let sun = Color::from_rgb(242, 186, 68);
            r.fill_circle(cx + size * 0.16, cy - size * 0.14, size * 0.22, sun);
            draw_cloud_shape(r, cx - size * 0.05, cy + size * 0.10, size * 0.72, secondary);
        }
        WeatherCondition::Cloudy | WeatherCondition::Fog => {
            draw_cloud_shape(r, cx, cy, size * 0.80, secondary);
        }
        WeatherCondition::Drizzle | WeatherCondition::Rain => {
            draw_cloud_shape(r, cx, cy - size * 0.12, size * 0.72, secondary);
            for i in -1..=1 {
                let dx = cx + i as f32 * size * 0.20;
                r.draw_line(
                    dx,
                    cy + size * 0.20,
                    dx - size * 0.06,
                    cy + size * 0.42,
                    1.6,
                    accent,
                );
            }
        }
        WeatherCondition::Snow => {
            draw_cloud_shape(r, cx, cy - size * 0.12, size * 0.72, secondary);
            for i in -1..=1 {
                r.fill_circle(
                    cx + i as f32 * size * 0.22,
                    cy + size * 0.30,
                    size * 0.06,
                    accent,
                );
            }
        }
        WeatherCondition::Storm => {
            draw_cloud_shape(r, cx, cy - size * 0.14, size * 0.74, secondary);
            let bolt = Color::from_rgb(242, 186, 68);
            r.draw_line(cx + 2.0, cy + size * 0.12, cx - 3.0, cy + size * 0.30, 1.8, bolt);
            r.draw_line(cx - 3.0, cy + size * 0.30, cx + 3.0, cy + size * 0.30, 1.8, bolt);
            r.draw_line(cx + 3.0, cy + size * 0.30, cx - 2.0, cy + size * 0.48, 1.8, bolt);
        }
    }
}

fn draw_cloud_shape(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    r.fill_circle(cx - size * 0.22, cy + size * 0.05, size * 0.20, color);
    r.fill_circle(cx + size * 0.02, cy - size * 0.06, size * 0.26, color);
    r.fill_circle(cx + size * 0.24, cy + size * 0.06, size * 0.18, color);
    r.fill_rounded_rect(
        rect(cx - size * 0.36, cy + size * 0.04, size * 0.72, size * 0.22),
        size * 0.11,
        color,
    );
}

/// Spotify-style minimalist microphone icon for Lyrics / Subtitles toggle.
pub fn draw_lyrics_mic(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let cap_w = size * 0.36;
    let cap_h = size * 0.54;
    let cap_r = rect(cx - cap_w * 0.5, cy - size * 0.44, cap_w, cap_h);
    r.stroke_rounded_rect(cap_r, cap_w * 0.5, 1.5, color);

    // Outer cradle U-shape (left, bottom, right)
    let u_w = size * 0.64;
    let u_top = cy - size * 0.10;
    let u_bot = cy + size * 0.22;
    r.draw_line(cx - u_w * 0.5, u_top, cx - u_w * 0.5, u_bot - 2.0, 1.4, color);
    r.draw_line(cx + u_w * 0.5, u_top, cx + u_w * 0.5, u_bot - 2.0, 1.4, color);
    r.draw_line(cx - u_w * 0.5, u_bot - 2.0, cx - u_w * 0.28, u_bot, 1.4, color);
    r.draw_line(cx + u_w * 0.5, u_bot - 2.0, cx + u_w * 0.28, u_bot, 1.4, color);
    r.draw_line(cx - u_w * 0.28, u_bot, cx + u_w * 0.28, u_bot, 1.4, color);

    // Stem + base
    r.draw_line(cx, u_bot, cx, cy + size * 0.42, 1.4, color);
    r.draw_line(cx - size * 0.22, cy + size * 0.42, cx + size * 0.22, cy + size * 0.42, 1.4, color);
}

pub fn draw_cpu_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let body = size * 0.56;
    let half = body * 0.5;
    r.stroke_rounded_rect(rect(cx - half, cy - half, body, body), 2.0, 1.3, color);
    r.fill_rounded_rect(rect(cx - half * 0.42, cy - half * 0.42, body * 0.42, body * 0.42), 1.0, color);
    let pin = size * 0.18;
    for d in [-half * 0.45, half * 0.45] {
        r.draw_line(cx + d, cy - half - pin, cx + d, cy - half, 1.2, color);
        r.draw_line(cx + d, cy + half, cx + d, cy + half + pin, 1.2, color);
        r.draw_line(cx - half - pin, cy + d, cx - half, cy + d, 1.2, color);
        r.draw_line(cx + half, cy + d, cx + half + pin, cy + d, 1.2, color);
    }
}

pub fn draw_ram_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let w = size * 0.86;
    let h = size * 0.48;
    let top = cy - h * 0.55;
    r.stroke_rounded_rect(rect(cx - w * 0.5, top, w, h), 1.8, 1.3, color);
    for i in -1..=1 {
        let px = cx + i as f32 * (w * 0.26);
        r.draw_line(px, top + h, px, top + h + size * 0.18, 1.3, color);
    }
}

pub fn draw_arrow_down(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let half = size * 0.38;
    r.draw_line(cx, cy - half, cx, cy + half, 1.5, color);
    r.draw_line(cx - half * 0.72, cy + half * 0.22, cx, cy + half, 1.5, color);
    r.draw_line(cx + half * 0.72, cy + half * 0.22, cx, cy + half, 1.5, color);
}

pub fn draw_arrow_up(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let half = size * 0.38;
    r.draw_line(cx, cy + half, cx, cy - half, 1.5, color);
    r.draw_line(cx - half * 0.72, cy - half * 0.22, cx, cy - half, 1.5, color);
    r.draw_line(cx + half * 0.72, cy - half * 0.22, cx, cy - half, 1.5, color);
}

pub fn draw_monitor_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let w = size * 0.88;
    let h = size * 0.58;
    let top = cy - size * 0.38;
    r.stroke_rounded_rect(rect(cx - w * 0.5, top, w, h), 2.0, 1.4, color);
    r.draw_line(cx, top + h, cx, top + h + size * 0.18, 1.4, color);
    r.draw_line(cx - w * 0.28, top + h + size * 0.18, cx + w * 0.28, top + h + size * 0.18, 1.4, color);
}

pub fn draw_crop_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let h = size * 0.38;
    let leg = size * 0.24;
    // Four crisp selection corners
    r.draw_line(cx - h, cy - h, cx - h + leg, cy - h, 1.5, color);
    r.draw_line(cx - h, cy - h, cx - h, cy - h + leg, 1.5, color);
    r.draw_line(cx + h, cy - h, cx + h - leg, cy - h, 1.5, color);
    r.draw_line(cx + h, cy - h, cx + h, cy - h + leg, 1.5, color);
    r.draw_line(cx - h, cy + h, cx - h + leg, cy + h, 1.5, color);
    r.draw_line(cx - h, cy + h, cx - h, cy + h - leg, 1.5, color);
    r.draw_line(cx + h, cy + h, cx + h - leg, cy + h, 1.5, color);
    r.draw_line(cx + h, cy + h, cx + h, cy + h - leg, 1.5, color);
}

pub fn draw_copy_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let s = size * 0.54;
    r.stroke_rounded_rect(rect(cx - s * 0.3, cy - s * 0.72, s, s * 1.1), 1.8, 1.3, color);
    r.stroke_rounded_rect(rect(cx - s * 0.72, cy - s * 0.3, s, s * 1.1), 1.8, 1.3, color);
}

pub fn draw_folder_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let w = size * 0.86;
    let h = size * 0.62;
    let left = cx - w * 0.5;
    let top = cy - h * 0.42;
    r.stroke_rounded_rect(rect(left, top, w, h), 2.0, 1.4, color);
    r.draw_line(left + 1.0, top, left + w * 0.42, top - size * 0.14, 1.4, color);
}

pub fn draw_sliders_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let half = size * 0.42;
    for (dy, kx) in [(-size * 0.24, -half * 0.3), (0.0, half * 0.35), (size * 0.24, -half * 0.1)] {
        r.draw_line(cx - half, cy + dy, cx + half, cy + dy, 1.3, color);
        r.fill_circle(cx + kx, cy + dy, 2.0, color);
    }
}

pub fn draw_palette_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    r.stroke_circle(cx, cy, size * 0.40, 1.4, color);
    r.fill_circle(cx - size * 0.14, cy - size * 0.10, 1.4, color);
    r.fill_circle(cx + size * 0.12, cy - size * 0.12, 1.4, color);
    r.fill_circle(cx - size * 0.12, cy + size * 0.14, 1.4, color);
}

pub fn draw_spark_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let h = size * 0.42;
    r.draw_line(cx, cy - h, cx, cy + h, 1.4, color);
    r.draw_line(cx - h, cy, cx + h, cy, 1.4, color);
    let d = h * 0.55;
    r.draw_line(cx - d, cy - d, cx + d, cy + d, 1.2, color);
    r.draw_line(cx + d, cy - d, cx - d, cy + d, 1.2, color);
}

pub fn draw_grid_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let s = size * 0.32;
    let g = size * 0.12;
    for dx in [-s - g * 0.5, g * 0.5] {
        for dy in [-s - g * 0.5, g * 0.5] {
            r.stroke_rounded_rect(rect(cx + dx, cy + dy, s, s), 1.4, 1.3, color);
        }
    }
}

pub fn draw_sun_small_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    r.stroke_circle(cx, cy, size * 0.24, 1.4, color);
    for i in 0..4 {
        let a = i as f32 * std::f32::consts::FRAC_PI_2;
        r.draw_line(
            cx + a.cos() * size * 0.34,
            cy + a.sin() * size * 0.34,
            cx + a.cos() * size * 0.46,
            cy + a.sin() * size * 0.46,
            1.3,
            color,
        );
    }
}

pub fn draw_cube_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let s = size * 0.68;
    r.stroke_rounded_rect(rect(cx - s * 0.5, cy - s * 0.5, s, s), 2.5, 1.4, color);
    r.draw_line(cx - s * 0.5, cy, cx + s * 0.5, cy, 1.2, color);
    r.draw_line(cx, cy - s * 0.5, cx, cy + s * 0.5, 1.2, color);
}

pub fn draw_info_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    r.stroke_circle(cx, cy, size * 0.42, 1.4, color);
    r.fill_circle(cx, cy - size * 0.16, 1.3, color);
    r.draw_line(cx, cy - size * 0.02, cx, cy + size * 0.22, 1.5, color);
}

/// Crisp vector Discord Clyde silhouette with twin eyes cut out in `eye_color`.
pub fn draw_discord_logo(
    r: &D2DRenderer,
    cx: f32,
    cy: f32,
    size: f32,
    color: Color,
    eye_color: Color,
) {
    let s = size * 0.5;
    unsafe {
        if let Ok(geom) = r.d2d_factory.CreatePathGeometry() {
            if let Ok(sink) = geom.Open() {
                // Iconic Clyde outline normalized around (cx, cy)
                let pts = [
                    (-0.62, -0.58), // top-left shoulder
                    (-0.24, -0.68), // top-left crest
                    (-0.18, -0.54), // top-left dip
                    (0.18, -0.54),  // top-right dip
                    (0.24, -0.68),  // top-right crest
                    (0.62, -0.58),  // top-right shoulder
                    (0.86, 0.24),   // right cheek
                    (0.56, 0.62),   // bottom-right corner
                    (0.32, 0.56),   // bottom-right notch
                    (0.22, 0.40),   // inner-right chin
                    (-0.22, 0.40),  // inner-left chin
                    (-0.32, 0.56),  // bottom-left notch
                    (-0.56, 0.62),  // bottom-left corner
                    (-0.86, 0.24),  // left cheek
                ];
                sink.BeginFigure(
                    D2D_POINT_2F {
                        x: cx + pts[0].0 * s,
                        y: cy + pts[0].1 * s,
                    },
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                for &(px, py) in &pts[1..] {
                    sink.AddLine(D2D_POINT_2F {
                        x: cx + px * s,
                        y: cy + py * s,
                    });
                }
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                r.set_brush(color);
                r.dc.FillGeometry(&geom, &r.brush, None);
            }
        }
    }
    // Twin Clyde eyes
    let eye_r = (size * 0.115).max(1.6);
    r.fill_circle(cx - size * 0.16, cy + size * 0.02, eye_r, eye_color);
    r.fill_circle(cx + size * 0.16, cy + size * 0.02, eye_r, eye_color);
}

/// Crisp vector WhatsApp speech bubble + handset silhouette.
pub fn draw_whatsapp_logo(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let rad = size * 0.44;
    r.stroke_circle(cx, cy - size * 0.02, rad, 1.65, color);

    // Classic bottom-left speech bubble tail
    let s = size * 0.5;
    unsafe {
        if let Ok(geom) = r.d2d_factory.CreatePathGeometry() {
            if let Ok(sink) = geom.Open() {
                sink.BeginFigure(
                    D2D_POINT_2F {
                        x: cx - 0.62 * s,
                        y: cy + 0.46 * s,
                    },
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                sink.AddLine(D2D_POINT_2F {
                    x: cx - 0.88 * s,
                    y: cy + 0.90 * s,
                });
                sink.AddLine(D2D_POINT_2F {
                    x: cx - 0.30 * s,
                    y: cy + 0.72 * s,
                });
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                r.set_brush(color);
                r.dc.FillGeometry(&geom, &r.brush, None);
            }
        }
    }

    // Classic diagonal curved phone handset inside bubble
    let p1 = (cx - size * 0.17, cy - size * 0.19);
    let p2 = (cx - size * 0.10, cy + size * 0.06);
    let p3 = (cx + size * 0.16, cy + size * 0.15);
    r.draw_line(p1.0, p1.1, p2.0, p2.1, 2.0, color);
    r.draw_line(p2.0, p2.1, p3.0, p3.1, 2.0, color);
    r.fill_circle(p1.0, p1.1, (size * 0.085).max(1.3), color);
    r.fill_circle(p3.0, p3.1, (size * 0.085).max(1.3), color);
}

/// Crisp eye-off icon for hiding the island into the system tray.
pub fn draw_eye_off(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let rx = size * 0.48;
    let ry = size * 0.28;
    // Upper & lower eye arcs approximated cleanly with symmetric segments
    r.draw_line(cx - rx, cy, cx - rx * 0.45, cy - ry, 1.4, color);
    r.draw_line(cx - rx * 0.45, cy - ry, cx + rx * 0.45, cy - ry, 1.4, color);
    r.draw_line(cx + rx * 0.45, cy - ry, cx + rx, cy, 1.4, color);
    r.draw_line(cx - rx, cy, cx - rx * 0.45, cy + ry, 1.4, color);
    r.draw_line(cx - rx * 0.45, cy + ry, cx + rx * 0.45, cy + ry, 1.4, color);
    r.draw_line(cx + rx * 0.45, cy + ry, cx + rx, cy, 1.4, color);
    // Pupil dot
    r.stroke_circle(cx, cy, size * 0.14, 1.3, color);
    // Diagonal slash
    r.draw_line(cx - rx * 0.78, cy - ry * 1.35, cx + rx * 0.78, cy + ry * 1.35, 1.5, color);
}

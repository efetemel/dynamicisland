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

pub fn draw_chevron_up(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let half = size * 0.45;
    r.draw_line(cx - half, cy + half * 0.45, cx, cy - half * 0.45, 1.7, color);
    r.draw_line(cx, cy - half * 0.45, cx + half, cy + half * 0.45, 1.7, color);
}

pub fn draw_chevron_down(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let half = size * 0.45;
    r.draw_line(cx - half, cy - half * 0.45, cx, cy + half * 0.45, 1.7, color);
    r.draw_line(cx, cy + half * 0.45, cx + half, cy - half * 0.45, 1.7, color);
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

/// Crisp circular refresh icon.
pub fn draw_refresh(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let rad = size * 0.38;
    // Draw a 290-degree arc via 10 crisp segments
    let steps = 10;
    let start_deg = -45.0f32;
    let span_deg = 285.0f32;
    for i in 0..steps {
        let a0 = (start_deg + span_deg * (i as f32 / steps as f32)).to_radians();
        let a1 = (start_deg + span_deg * ((i + 1) as f32 / steps as f32)).to_radians();
        r.draw_line(
            cx + rad * a0.cos(),
            cy + rad * a0.sin(),
            cx + rad * a1.cos(),
            cy + rad * a1.sin(),
            1.45,
            color,
        );
    }
    // Arrowhead at top-right
    let tip_x = cx + rad * (-45.0f32).to_radians().cos();
    let tip_y = cy + rad * (-45.0f32).to_radians().sin();
    r.draw_line(tip_x, tip_y, tip_x - 3.2, tip_y - 0.6, 1.45, color);
    r.draw_line(tip_x, tip_y, tip_x + 0.5, tip_y - 3.4, 1.45, color);
}

/// Crisp minimal 1.4px vector icon per plugin ID.
pub fn draw_plugin_icon(r: &D2DRenderer, plugin_id: &str, cx: f32, cy: f32, size: f32, color: Color) {
    let h = size * 0.5;
    match plugin_id {
        "battery-devices" => {
            // Horizontal battery body + terminal nub
            let bw = size * 0.82;
            let bh = size * 0.50;
            r.stroke_rounded_rect(rect(cx - bw * 0.54, cy - bh * 0.5, bw, bh), 2.0, 1.3, color);
            r.fill_rounded_rect(
                rect(cx - bw * 0.36, cy - bh * 0.24, bw * 0.45, bh * 0.48),
                0.8,
                color,
            );
            r.fill_rounded_rect(
                rect(cx + bw * 0.48, cy - bh * 0.2, 1.8, bh * 0.4),
                0.7,
                color,
            );
        }
        "match-fixtures" => {
            // Pitch / ball emblem
            r.stroke_circle(cx, cy, h * 0.82, 1.3, color);
            r.fill_circle(cx, cy, h * 0.24, color);
            r.draw_line(cx - h * 0.72, cy, cx - h * 0.28, cy, 1.1, color);
            r.draw_line(cx + h * 0.28, cy, cx + h * 0.72, cy, 1.1, color);
            r.draw_line(cx, cy - h * 0.72, cx, cy - h * 0.28, 1.1, color);
        }
        "audio-mixer" => {
            // Crisp equalizer / audio waves
            let bars = [(-0.34, 0.38), (0.0, 0.74), (0.34, 0.52)];
            for (ox, bh) in bars {
                let x = cx + ox * size;
                let hh = bh * h;
                r.draw_line(x, cy - hh, x, cy + hh, 1.6, color);
            }
        }
        "clipboard-history" => {
            // Minimal clipboard outline + top clip
            let w = size * 0.68;
            let hh = size * 0.80;
            r.stroke_rounded_rect(rect(cx - w * 0.5, cy - hh * 0.44, w, hh * 0.94), 1.8, 1.3, color);
            r.fill_rounded_rect(rect(cx - w * 0.24, cy - hh * 0.54, w * 0.48, 2.2), 1.0, color);
            r.draw_line(cx - w * 0.24, cy - 0.5, cx + w * 0.24, cy - 0.5, 1.1, color);
            r.draw_line(cx - w * 0.24, cy + 2.4, cx + w * 0.14, cy + 2.4, 1.1, color);
        }
        "net-ping" => {
            // Pulse / latency waveform
            r.draw_line(cx - h * 0.88, cy + 1.0, cx - h * 0.40, cy + 1.0, 1.35, color);
            r.draw_line(cx - h * 0.40, cy + 1.0, cx - h * 0.12, cy - h * 0.68, 1.35, color);
            r.draw_line(cx - h * 0.12, cy - h * 0.68, cx + h * 0.18, cy + h * 0.58, 1.35, color);
            r.draw_line(cx + h * 0.18, cy + h * 0.58, cx + h * 0.44, cy + 1.0, 1.35, color);
            r.draw_line(cx + h * 0.44, cy + 1.0, cx + h * 0.88, cy + 1.0, 1.35, color);
        }
        "market-ticker" => {
            // Rising trend line
            r.draw_line(cx - h * 0.78, cy + h * 0.48, cx - h * 0.16, cy - h * 0.08, 1.45, color);
            r.draw_line(cx - h * 0.16, cy - h * 0.08, cx + h * 0.18, cy + h * 0.20, 1.45, color);
            r.draw_line(cx + h * 0.18, cy + h * 0.20, cx + h * 0.76, cy - h * 0.52, 1.45, color);
            r.draw_line(cx + h * 0.42, cy - h * 0.52, cx + h * 0.76, cy - h * 0.52, 1.45, color);
            r.draw_line(cx + h * 0.76, cy - h * 0.52, cx + h * 0.76, cy - h * 0.16, 1.45, color);
        }
        "steam-tracker" => {
            // Download arrow + tray
            r.draw_line(cx, cy - h * 0.70, cx, cy + h * 0.28, 1.45, color);
            r.draw_line(cx - h * 0.38, cy - h * 0.06, cx, cy + h * 0.32, 1.45, color);
            r.draw_line(cx + h * 0.38, cy - h * 0.06, cx, cy + h * 0.32, 1.45, color);
            r.draw_line(cx - h * 0.62, cy + h * 0.66, cx + h * 0.62, cy + h * 0.66, 1.45, color);
        }
        "quick-timer" => {
            // Stopwatch circle + crown + hand
            r.stroke_circle(cx, cy + 0.8, h * 0.72, 1.3, color);
            r.draw_line(cx - 2.0, cy - h * 0.82, cx + 2.0, cy - h * 0.82, 1.3, color);
            r.draw_line(cx, cy + 0.8, cx, cy - h * 0.35, 1.3, color);
            r.draw_line(cx, cy + 0.8, cx + h * 0.36, cy + 0.8, 1.3, color);
        }
        "quick-translate" => {
            // Clean dual-arrow / language glyph
            r.draw_line(cx - h * 0.75, cy - h * 0.30, cx + h * 0.65, cy - h * 0.30, 1.3, color);
            r.draw_line(cx + h * 0.32, cy - h * 0.62, cx + h * 0.68, cy - h * 0.30, 1.3, color);
            r.draw_line(cx + h * 0.75, cy + h * 0.32, cx - h * 0.65, cy + h * 0.32, 1.3, color);
            r.draw_line(cx - h * 0.32, cy + h * 0.64, cx - h * 0.68, cy + h * 0.32, 1.3, color);
        }
        "color-picker" => {
            // Minimal eyedropper diagonal silhouette
            r.draw_line(cx - h * 0.68, cy + h * 0.68, cx + h * 0.25, cy - h * 0.25, 1.5, color);
            r.fill_circle(cx + h * 0.44, cy - h * 0.44, h * 0.32, color);
            r.draw_line(cx - h * 0.08, cy - h * 0.38, cx + h * 0.38, cy + h * 0.08, 1.3, color);
        }
        _ => {
            // Default plugin square
            r.stroke_rounded_rect(rect(cx - h * 0.65, cy - h * 0.65, h * 1.3, h * 1.3), 2.0, 1.3, color);
        }
    }
}

/// Monoline WinUI 3 navigation icon for each IslandTab (used in the WinUI 3 top icon dock).
pub fn draw_tab_icon(
    r: &D2DRenderer,
    tab: crate::config::IslandTab,
    cx: f32,
    cy: f32,
    size: f32,
    color: Color,
) {
    use crate::config::IslandTab;
    let h = size * 0.5;
    let sw = 1.35;
    match tab {
        IslandTab::Overview => {
            // Minimalist house / overview icon
            r.draw_line(cx - h * 0.80, cy - h * 0.06, cx, cy - h * 0.78, sw, color);
            r.draw_line(cx, cy - h * 0.78, cx + h * 0.80, cy - h * 0.06, sw, color);
            r.draw_line(cx - h * 0.58, cy - h * 0.12, cx - h * 0.58, cy + h * 0.72, sw, color);
            r.draw_line(cx + h * 0.58, cy - h * 0.12, cx + h * 0.58, cy + h * 0.72, sw, color);
            r.draw_line(cx - h * 0.58, cy + h * 0.72, cx + h * 0.58, cy + h * 0.72, sw, color);
        }
        IslandTab::Media => {
            // Beamed eighth music notes (matches reference top-left icon)
            r.draw_line(cx - h * 0.34, cy + h * 0.42, cx - h * 0.34, cy - h * 0.62, sw, color);
            r.draw_line(cx + h * 0.54, cy + h * 0.28, cx + h * 0.54, cy - h * 0.76, sw, color);
            r.draw_line(cx - h * 0.34, cy - h * 0.62, cx + h * 0.54, cy - h * 0.76, sw + 0.3, color);
            r.stroke_circle(cx - h * 0.54, cy + h * 0.48, h * 0.24, sw, color);
            r.stroke_circle(cx + h * 0.34, cy + h * 0.34, h * 0.24, sw, color);
        }
        IslandTab::Calendar => {
            r.stroke_rounded_rect(
                rect(cx - h * 0.74, cy - h * 0.62, h * 1.48, h * 1.38),
                2.5,
                sw,
                color,
            );
            r.draw_line(cx - h * 0.74, cy - h * 0.18, cx + h * 0.74, cy - h * 0.18, sw, color);
            r.draw_line(cx - h * 0.36, cy - h * 0.82, cx - h * 0.36, cy - h * 0.46, sw, color);
            r.draw_line(cx + h * 0.36, cy - h * 0.82, cx + h * 0.36, cy - h * 0.46, sw, color);
            r.fill_circle(cx - h * 0.28, cy + h * 0.22, 1.2, color);
            r.fill_circle(cx + h * 0.28, cy + h * 0.22, 1.2, color);
        }
        IslandTab::System => {
            // Activity / pulse monitor box
            r.stroke_rounded_rect(
                rect(cx - h * 0.78, cy - h * 0.68, h * 1.56, h * 1.36),
                2.5,
                sw,
                color,
            );
            r.draw_line(cx - h * 0.56, cy + h * 0.08, cx - h * 0.24, cy + h * 0.08, sw, color);
            r.draw_line(cx - h * 0.24, cy + h * 0.08, cx - h * 0.06, cy - h * 0.36, sw, color);
            r.draw_line(cx - h * 0.06, cy - h * 0.36, cx + h * 0.16, cy + h * 0.34, sw, color);
            r.draw_line(cx + h * 0.16, cy + h * 0.34, cx + h * 0.32, cy + h * 0.08, sw, color);
            r.draw_line(cx + h * 0.32, cy + h * 0.08, cx + h * 0.56, cy + h * 0.08, sw, color);
        }
        IslandTab::Weather => {
            draw_sun_small_icon(r, cx, cy, size * 0.92, color);
        }
        IslandTab::Notifications => {
            // Crisp bell outline
            r.stroke_rounded_rect(
                rect(cx - h * 0.54, cy - h * 0.66, h * 1.08, h * 1.04),
                h * 0.52,
                sw,
                color,
            );
            r.draw_line(cx - h * 0.72, cy + h * 0.38, cx + h * 0.72, cy + h * 0.38, sw, color);
            r.fill_circle(cx, cy + h * 0.68, 1.5, color);
        }
        IslandTab::Screenshot => {
            // Image / frame icon
            r.stroke_rounded_rect(
                rect(cx - h * 0.78, cy - h * 0.66, h * 1.56, h * 1.32),
                2.5,
                sw,
                color,
            );
            r.fill_circle(cx - h * 0.32, cy - h * 0.24, 1.4, color);
            r.draw_line(cx - h * 0.58, cy + h * 0.42, cx - h * 0.10, cy - h * 0.02, sw, color);
            r.draw_line(cx - h * 0.10, cy - h * 0.02, cx + h * 0.18, cy + h * 0.22, sw, color);
            r.draw_line(cx + h * 0.18, cy + h * 0.22, cx + h * 0.46, cy - h * 0.10, sw, color);
            r.draw_line(cx + h * 0.46, cy - h * 0.10, cx + h * 0.66, cy + h * 0.42, sw, color);
        }
        IslandTab::Plugins => {
            draw_grid_icon(r, cx, cy, size * 0.92, color);
        }
        IslandTab::ControlCenter => {
            draw_settings_gear(r, cx, cy, size * 0.44, color);
        }
    }
}

pub fn draw_volume_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, muted: bool, color: Color) {
    let h = size * 0.5;
    let sw = 1.35;
    // Speaker body
    r.stroke_rounded_rect(
        rect(cx - h * 0.82, cy - h * 0.28, h * 0.42, h * 0.56),
        1.0,
        sw,
        color,
    );
    // Speaker cone
    r.draw_line(cx - h * 0.40, cy - h * 0.28, cx + h * 0.05, cy - h * 0.64, sw, color);
    r.draw_line(cx + h * 0.05, cy - h * 0.64, cx + h * 0.05, cy + h * 0.64, sw, color);
    r.draw_line(cx + h * 0.05, cy + h * 0.64, cx - h * 0.40, cy + h * 0.28, sw, color);
    if muted {
        r.draw_line(cx + h * 0.30, cy - h * 0.32, cx + h * 0.86, cy + h * 0.32, sw, color);
        r.draw_line(cx + h * 0.86, cy - h * 0.32, cx + h * 0.30, cy + h * 0.32, sw, color);
    } else {
        // Two clean sound wave curves
        r.draw_line(cx + h * 0.34, cy - h * 0.34, cx + h * 0.48, cy, sw, color);
        r.draw_line(cx + h * 0.48, cy, cx + h * 0.34, cy + h * 0.34, sw, color);
        r.draw_line(cx + h * 0.60, cy - h * 0.56, cx + h * 0.80, cy, sw, color);
        r.draw_line(cx + h * 0.80, cy, cx + h * 0.60, cy + h * 0.56, sw, color);
    }
}

pub fn draw_mixer_list_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let h = size * 0.5;
    for row in [-0.52_f32, 0.0, 0.52] {
        let y = cy + row * h;
        r.fill_circle(cx - h * 0.62, y, 1.2, color);
        r.draw_line(cx - h * 0.24, y, cx + h * 0.72, y, 1.35, color);
    }
}

pub fn draw_wifi_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let h = size * 0.5;
    let sw = 1.45;
    // Dot at bottom
    r.fill_circle(cx, cy + h * 0.54, 1.7, color);
    // Inner arc
    r.draw_line(cx - h * 0.34, cy + h * 0.14, cx, cy - h * 0.04, sw, color);
    r.draw_line(cx, cy - h * 0.04, cx + h * 0.34, cy + h * 0.14, sw, color);
    // Middle arc
    r.draw_line(cx - h * 0.62, cy - h * 0.16, cx, cy - h * 0.44, sw, color);
    r.draw_line(cx, cy - h * 0.44, cx + h * 0.62, cy - h * 0.16, sw, color);
    // Outer arc
    r.draw_line(cx - h * 0.88, cy - h * 0.44, cx, cy - h * 0.78, sw, color);
    r.draw_line(cx, cy - h * 0.78, cx + h * 0.88, cy - h * 0.44, sw, color);
}

pub fn draw_bluetooth_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let h = size * 0.5;
    let sw = 1.4;
    r.draw_line(cx, cy - h * 0.82, cx, cy + h * 0.82, sw, color);
    r.draw_line(cx, cy - h * 0.82, cx + h * 0.52, cy - h * 0.36, sw, color);
    r.draw_line(cx + h * 0.52, cy - h * 0.36, cx - h * 0.48, cy + h * 0.42, sw, color);
    r.draw_line(cx - h * 0.48, cy - h * 0.42, cx + h * 0.52, cy + h * 0.36, sw, color);
    r.draw_line(cx + h * 0.52, cy + h * 0.36, cx, cy + h * 0.82, sw, color);
}

pub fn draw_airplane_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let h = size * 0.5;
    let sw = 1.5;
    // Fuselage
    r.draw_line(cx - h * 0.78, cy, cx + h * 0.78, cy, sw + 0.3, color);
    // Main wings
    r.draw_line(cx - h * 0.08, cy, cx - h * 0.36, cy - h * 0.76, sw, color);
    r.draw_line(cx + h * 0.24, cy, cx - h * 0.36, cy - h * 0.76, sw, color);
    r.draw_line(cx - h * 0.08, cy, cx - h * 0.36, cy + h * 0.76, sw, color);
    r.draw_line(cx + h * 0.24, cy, cx - h * 0.36, cy + h * 0.76, sw, color);
    // Tail fin
    r.draw_line(cx - h * 0.64, cy, cx - h * 0.82, cy - h * 0.34, sw, color);
    r.draw_line(cx - h * 0.64, cy, cx - h * 0.82, cy + h * 0.34, sw, color);
}

pub fn draw_accessibility_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let h = size * 0.5;
    let sw = 1.4;
    r.stroke_circle(cx, cy - h * 0.58, h * 0.22, sw, color);
    r.draw_line(cx - h * 0.68, cy - h * 0.16, cx + h * 0.68, cy - h * 0.16, sw, color);
    r.draw_line(cx, cy - h * 0.16, cx, cy + h * 0.26, sw, color);
    r.draw_line(cx, cy + h * 0.26, cx - h * 0.38, cy + h * 0.78, sw, color);
    r.draw_line(cx, cy + h * 0.26, cx + h * 0.38, cy + h * 0.78, sw, color);
}

pub fn draw_leaf_power_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let h = size * 0.5;
    let sw = 1.4;
    // Leaf contour
    r.draw_line(cx - h * 0.62, cy + h * 0.58, cx + h * 0.62, cy - h * 0.62, sw, color);
    r.draw_line(cx - h * 0.42, cy + h * 0.38, cx - h * 0.48, cy - h * 0.28, sw, color);
    r.draw_line(cx - h * 0.48, cy - h * 0.28, cx + h * 0.62, cy - h * 0.62, sw, color);
    r.draw_line(cx - h * 0.42, cy + h * 0.38, cx + h * 0.28, cy + h * 0.44, sw, color);
    r.draw_line(cx + h * 0.28, cy + h * 0.44, cx + h * 0.62, cy - h * 0.62, sw, color);
}

pub fn draw_captions_icon(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let h = size * 0.5;
    let sw = 1.35;
    r.stroke_rounded_rect(
        rect(cx - h * 0.82, cy - h * 0.62, h * 1.64, h * 1.24),
        2.5,
        sw,
        color,
    );
    r.draw_line(cx - h * 0.52, cy + h * 0.04, cx - h * 0.04, cy + h * 0.04, sw, color);
    r.draw_line(cx + h * 0.14, cy + h * 0.04, cx + h * 0.52, cy + h * 0.04, sw, color);
    r.draw_line(cx - h * 0.52, cy + h * 0.32, cx + h * 0.14, cy + h * 0.32, sw, color);
    r.draw_line(cx + h * 0.32, cy + h * 0.32, cx + h * 0.52, cy + h * 0.32, sw, color);
}

fn fill_triangle(r: &D2DRenderer, p0: D2D_POINT_2F, p1: D2D_POINT_2F, p2: D2D_POINT_2F, color: Color) {
    unsafe {
        if let Ok(geom) = r.d2d_factory.CreatePathGeometry() {
            if let Ok(sink) = geom.Open() {
                sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLine(p1);
                sink.AddLine(p2);
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                r.set_brush(color);
                r.dc.FillGeometry(&geom, &r.brush, None);
            }
        }
    }
}

pub fn draw_double_prev(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let s = size * 0.46;
    for dx in [-s * 0.48, s * 0.42] {
        let tx = cx + dx;
        fill_triangle(
            r,
            D2D_POINT_2F { x: tx - s * 0.52, y: cy },
            D2D_POINT_2F { x: tx + s * 0.46, y: cy - s * 0.62 },
            D2D_POINT_2F { x: tx + s * 0.46, y: cy + s * 0.62 },
            color,
        );
    }
}

pub fn draw_double_next(r: &D2DRenderer, cx: f32, cy: f32, size: f32, color: Color) {
    let s = size * 0.46;
    for dx in [-s * 0.42, s * 0.48] {
        let tx = cx + dx;
        fill_triangle(
            r,
            D2D_POINT_2F { x: tx + s * 0.52, y: cy },
            D2D_POINT_2F { x: tx - s * 0.46, y: cy - s * 0.62 },
            D2D_POINT_2F { x: tx - s * 0.46, y: cy + s * 0.62 },
            color,
        );
    }
}

/// Animated microphone icon: `mute_t` in `0.0..=1.0` smoothly draws a diagonal mute slash
/// and subtly pulses scale when toggling between active and muted.
pub fn draw_mic_animated(r: &D2DRenderer, cx: f32, cy: f32, size: f32, mute_t: f32, color: Color) {
    let t = mute_t.clamp(0.0, 1.0);
    // Subtle spring bounce pulse during transition
    let pulse = 1.0 + (t * std::f32::consts::PI).sin() * 0.10;
    let h = size * 0.5 * pulse;
    let sw = 1.4;

    // Capsule body
    r.stroke_rounded_rect(
        rect(cx - h * 0.34, cy - h * 0.84, h * 0.68, h * 1.04),
        h * 0.34,
        sw,
        color,
    );
    // U-cradle
    r.draw_line(cx - h * 0.62, cy - h * 0.04, cx - h * 0.62, cy + h * 0.24, sw, color);
    r.draw_line(cx + h * 0.62, cy - h * 0.04, cx + h * 0.62, cy + h * 0.24, sw, color);
    r.draw_line(cx - h * 0.62, cy + h * 0.24, cx - h * 0.32, cy + h * 0.52, sw, color);
    r.draw_line(cx + h * 0.62, cy + h * 0.24, cx + h * 0.32, cy + h * 0.52, sw, color);
    r.draw_line(cx - h * 0.32, cy + h * 0.52, cx + h * 0.32, cy + h * 0.52, sw, color);
    // Stand stem & base
    r.draw_line(cx, cy + h * 0.52, cx, cy + h * 0.86, sw, color);
    r.draw_line(cx - h * 0.40, cy + h * 0.86, cx + h * 0.40, cy + h * 0.86, sw, color);

    // Animated diagonal mute slash growing from top-left to bottom-right
    if t > 0.03 {
        let sx = cx - h * 0.82;
        let sy = cy - h * 0.78;
        let ex = sx + (h * 1.64) * t;
        let ey = sy + (h * 1.56) * t;
        r.draw_line(sx, sy, ex, ey, sw + 0.35, color.mul_alpha(t.min(1.0)));
    }
}

/// Animated theme icon: smoothly morphs between a radiant Sun (`dark_t = 0.0`)
/// and a crisp Crescent Moon (`dark_t = 1.0`) with rotation & ray retraction.
pub fn draw_theme_animated(r: &D2DRenderer, cx: f32, cy: f32, size: f32, dark_t: f32, color: Color) {
    let t = dark_t.clamp(0.0, 1.0);
    let h = size * 0.5;
    let sw = 1.4;

    // 1. Sun (fades & rotates out as dark_t -> 1.0)
    let sun_vis = (1.0 - t * 1.35).clamp(0.0, 1.0);
    if sun_vis > 0.02 {
        let sun_col = color.mul_alpha(sun_vis);
        let core_r = h * (0.42 - t * 0.10).max(0.20);
        r.stroke_circle(cx, cy, core_r, sw, sun_col);
        let rot = t * 1.1;
        let inner = h * 0.64;
        let outer = h * (0.64 + 0.30 * sun_vis);
        for i in 0..8 {
            let ang = rot + (i as f32) * (std::f32::consts::TAU / 8.0);
            let (s, c) = ang.sin_cos();
            r.draw_line(cx + c * inner, cy + s * inner, cx + c * outer, cy + s * outer, sw, sun_col);
        }
    }

    // 2. Crescent Moon (rotates & scales cleanly in as dark_t -> 1.0)
    let moon_vis = ((t - 0.25) / 0.75).clamp(0.0, 1.0);
    if moon_vis > 0.02 {
        let moon_col = color.mul_alpha(moon_vis);
        let scale = 0.72 + 0.28 * moon_vis;
        let rad = h * 0.76 * scale;
        let rot = (1.0 - moon_vis) * -0.75;
        // Draw crisp crescent polygon using outer arc + inner offset arc (zero heap allocation, symmetric rotation)
        let mut pts = [D2D_POINT_2F { x: 0.0, y: 0.0 }; 28];
        let mut pt_len = 0usize;
        let start_a = -0.78 + rot;
        let end_a = 3.92 + rot;
        for i in 0..=14 {
            let a = start_a + (end_a - start_a) * (i as f32 / 14.0);
            pts[pt_len] = D2D_POINT_2F {
                x: cx + a.cos() * rad,
                y: cy + a.sin() * rad,
            };
            pt_len += 1;
        }
        // Inner cutout curve returning from end to start (rotated rigidly with moon)
        let base_dx = 0.36 * rad * 0.55_f32.cos();
        let base_dy = 0.36 * rad * 0.55_f32.sin() - 0.22 * rad;
        let (sin_r, cos_r) = rot.sin_cos();
        let cut_dx = base_dx * cos_r - base_dy * sin_r;
        let cut_dy = base_dx * sin_r + base_dy * cos_r;
        let cut_r = rad * 0.78;
        let inner_start = 3.55 + rot;
        let inner_end = -0.42 + rot;
        for i in 0..=12 {
            let a = inner_start + (inner_end - inner_start) * (i as f32 / 12.0);
            pts[pt_len] = D2D_POINT_2F {
                x: cx + cut_dx + a.cos() * cut_r,
                y: cy + cut_dy + a.sin() * cut_r,
            };
            pt_len += 1;
        }
        unsafe {
            if let Ok(geom) = r.d2d_factory.CreatePathGeometry() {
                if let Ok(sink) = geom.Open() {
                    sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_FILLED);
                    for p in &pts[1..pt_len] {
                        sink.AddLine(*p);
                    }
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    let _ = sink.Close();
                    r.set_brush(moon_col);
                    r.dc.FillGeometry(&geom, &r.brush, None);
                }
            }
        }
    }
}

/// Animated speaker/mute icon: `mute_t` in `0.0..=1.0` smoothly retracts sound waves
/// and animates a crisp X mute mark in place.
pub fn draw_volume_animated(r: &D2DRenderer, cx: f32, cy: f32, size: f32, mute_t: f32, color: Color) {
    let t = mute_t.clamp(0.0, 1.0);
    let pulse = 1.0 + (t * std::f32::consts::PI).sin() * 0.12;
    let h = size * 0.5 * pulse;
    let sw = 1.35;

    // Speaker body + cone
    r.stroke_rounded_rect(
        rect(cx - h * 0.84, cy - h * 0.28, h * 0.42, h * 0.56),
        1.0,
        sw,
        color,
    );
    r.draw_line(cx - h * 0.42, cy - h * 0.28, cx + h * 0.04, cy - h * 0.64, sw, color);
    r.draw_line(cx + h * 0.04, cy - h * 0.64, cx + h * 0.04, cy + h * 0.64, sw, color);
    r.draw_line(cx + h * 0.04, cy + h * 0.64, cx - h * 0.42, cy + h * 0.28, sw, color);

    // Sound waves smoothly shrink & fade out as mute_t -> 1.0
    let wave_vis = (1.0 - t * 1.4).clamp(0.0, 1.0);
    if wave_vis > 0.02 {
        let wc = color.mul_alpha(wave_vis);
        let shift = (1.0 - wave_vis) * -h * 0.18;
        r.draw_line(cx + h * 0.34 + shift, cy - h * 0.34 * wave_vis, cx + h * 0.48 + shift, cy, sw, wc);
        r.draw_line(cx + h * 0.48 + shift, cy, cx + h * 0.34 + shift, cy + h * 0.34 * wave_vis, sw, wc);
        r.draw_line(cx + h * 0.60 + shift, cy - h * 0.56 * wave_vis, cx + h * 0.80 + shift, cy, sw, wc);
        r.draw_line(cx + h * 0.80 + shift, cy, cx + h * 0.60 + shift, cy + h * 0.56 * wave_vis, sw, wc);
    }

    // Crisp X mute mark animates in as mute_t -> 1.0
    let x_vis = ((t - 0.2) / 0.8).clamp(0.0, 1.0);
    if x_vis > 0.02 {
        let xc = color.mul_alpha(x_vis);
        let x0 = cx + h * 0.32;
        let x1 = cx + h * 0.84;
        let y0 = cy - h * 0.30;
        let y1 = cy + h * 0.30;
        r.draw_line(x0, y0, x0 + (x1 - x0) * x_vis, y0 + (y1 - y0) * x_vis, sw + 0.15, xc);
        r.draw_line(x1, y0, x1 - (x1 - x0) * x_vis, y0 + (y1 - y0) * x_vis, sw + 0.15, xc);
    }
}

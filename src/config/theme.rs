use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorMode {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePreset {
    Obsidian,
    Mediterranean,
    ForestAmber,
    Terracotta,
    LiquidGlass,
    WinUI3,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 6] = [
        ThemePreset::Obsidian,
        ThemePreset::Mediterranean,
        ThemePreset::ForestAmber,
        ThemePreset::Terracotta,
        ThemePreset::LiquidGlass,
        ThemePreset::WinUI3,
    ];

    pub fn i18n_key(&self) -> &'static str {
        match self {
            ThemePreset::Obsidian => "theme_obsidian",
            ThemePreset::Mediterranean => "theme_mediterranean",
            ThemePreset::ForestAmber => "theme_forest",
            ThemePreset::Terracotta => "theme_terracotta",
            ThemePreset::LiquidGlass => "theme_liquid_glass",
            ThemePreset::WinUI3 => "theme_winui3",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: 1.0,
        }
    }

    pub const fn from_rgba(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a,
        }
    }

    pub fn with_alpha(mut self, a: f32) -> Self {
        self.a = a.clamp(0.0, 1.0);
        self
    }

    pub fn mul_alpha(mut self, factor: f32) -> Self {
        self.a = (self.a * factor).clamp(0.0, 1.0);
        self
    }

    pub fn from_hex(hex: &str) -> Option<Self> {
        let s = hex.trim().trim_start_matches('#');
        if !s.is_ascii() {
            return None;
        }
        if s.len() == 6 {
            let r = u8::from_str_radix(&s[0..2], 16).ok()?;
            let g = u8::from_str_radix(&s[2..4], 16).ok()?;
            let b = u8::from_str_radix(&s[4..6], 16).ok()?;
            Some(Self::from_rgb(r, g, b))
        } else if s.len() == 8 {
            let r = u8::from_str_radix(&s[0..2], 16).ok()?;
            let g = u8::from_str_radix(&s[2..4], 16).ok()?;
            let b = u8::from_str_radix(&s[4..6], 16).ok()?;
            let a = u8::from_str_radix(&s[6..8], 16).ok()?;
            Some(Self::from_rgba(r, g, b, a as f32 / 255.0))
        } else {
            None
        }
    }

    pub fn to_hex(&self) -> String {
        format!(
            "#{:02X}{:02X}{:02X}",
            (self.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        )
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }

    pub fn luminance(&self) -> f32 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }

    /// Derives a rich, legible Spotify-style background wash and vibrant accent from album art.
    pub fn media_art_palette(dominant: Color, dark_mode: bool) -> (Color, Color, Color) {
        let max_c = dominant.r.max(dominant.g).max(dominant.b);
        let min_c = dominant.r.min(dominant.g).min(dominant.b);
        let sat = if max_c > 0.001 {
            (max_c - min_c) / max_c
        } else {
            0.0
        };
        let lum = dominant.luminance();

        // Normalize into a rich mid-tone base so white Spotify lyrics are always crisp
        let scale = if lum > 0.05 {
            (0.28 / lum).clamp(0.35, 1.6)
        } else {
            1.0
        };
        let rich = Color {
            r: (dominant.r * scale).clamp(0.08, 0.56),
            g: (dominant.g * scale).clamp(0.08, 0.56),
            b: (dominant.b * scale).clamp(0.08, 0.56),
            a: 1.0,
        };

        // Soft ambient card wash for normal Media tab
        let card_bg = if dark_mode {
            Color::from_rgb(16, 18, 22).lerp(rich, if sat > 0.12 { 0.52 } else { 0.25 })
        } else {
            Color::from_rgb(242, 243, 246).lerp(dominant, if sat > 0.12 { 0.18 } else { 0.08 })
        };

        // Spotify Lyrics full-bleed backdrop (always deep enough for pure white text)
        let lyrics_bg = if sat > 0.10 {
            Color::from_rgb(18, 20, 26).lerp(rich, 0.82)
        } else {
            Color::from_rgb(28, 31, 38)
        };

        // Crisp readable accent for progress bar & controls
        let accent_scale = if lum > 0.05 {
            (0.68 / lum).clamp(0.85, 2.2)
        } else {
            1.0
        };
        let art_accent = if sat > 0.12 {
            Color {
                r: (dominant.r * accent_scale).clamp(0.25, 0.96),
                g: (dominant.g * accent_scale).clamp(0.25, 0.96),
                b: (dominant.b * accent_scale).clamp(0.25, 0.96),
                a: 1.0,
            }
        } else if dark_mode {
            Color::from_rgb(235, 238, 244)
        } else {
            Color::from_rgb(32, 36, 44)
        };

        (card_bg, lyrics_bg, art_accent)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CustomColors {
    pub background: Option<String>,
    pub surface: Option<String>,
    pub accent: Option<String>,
    pub text_primary: Option<String>,
    pub text_secondary: Option<String>,
    pub border: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub background: Color,
    pub surface: Color,
    pub surface_hover: Color,
    pub border: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub chart_down: Color,
    pub chart_up: Color,
}

impl ThemePalette {
    pub fn resolve(
        preset: ThemePreset,
        mode: ColorMode,
        opacity: f32,
        custom: &CustomColors,
    ) -> Self {
        let mut p = match (preset, mode) {
            // 1. Obsidian / Porcelain — refined monochrome craft
            (ThemePreset::Obsidian, ColorMode::Dark) => Self {
                background: Color::from_rgb(13, 14, 17),
                surface: Color::from_rgb(24, 26, 31),
                surface_hover: Color::from_rgb(35, 38, 46),
                border: Color::from_rgba(255, 255, 255, 0.10),
                text_primary: Color::from_rgb(244, 245, 247),
                text_secondary: Color::from_rgb(152, 158, 170),
                accent: Color::from_rgb(235, 238, 244),
                accent_text: Color::from_rgb(14, 15, 18),
                success: Color::from_rgb(74, 201, 134),
                warning: Color::from_rgb(236, 178, 72),
                danger: Color::from_rgb(229, 98, 92),
                chart_down: Color::from_rgb(94, 185, 240),
                chart_up: Color::from_rgb(232, 158, 86),
            },
            (ThemePreset::Obsidian, ColorMode::Light) => Self {
                background: Color::from_rgb(247, 247, 245),
                surface: Color::from_rgb(235, 236, 233),
                surface_hover: Color::from_rgb(222, 224, 220),
                border: Color::from_rgba(18, 20, 24, 0.11),
                text_primary: Color::from_rgb(20, 22, 26),
                text_secondary: Color::from_rgb(96, 102, 112),
                accent: Color::from_rgb(28, 31, 38),
                accent_text: Color::from_rgb(250, 250, 248),
                success: Color::from_rgb(30, 146, 86),
                warning: Color::from_rgb(196, 128, 24),
                danger: Color::from_rgb(196, 62, 58),
                chart_down: Color::from_rgb(30, 122, 188),
                chart_up: Color::from_rgb(194, 106, 38),
            },

            // 2. Mediterranean — Deep Aegean Blue & Warm Coral
            (ThemePreset::Mediterranean, ColorMode::Dark) => Self {
                background: Color::from_rgb(12, 22, 34),
                surface: Color::from_rgb(20, 35, 52),
                surface_hover: Color::from_rgb(30, 49, 72),
                border: Color::from_rgba(130, 195, 245, 0.16),
                text_primary: Color::from_rgb(240, 247, 254),
                text_secondary: Color::from_rgb(146, 174, 201),
                accent: Color::from_rgb(56, 169, 232),
                accent_text: Color::from_rgb(10, 18, 28),
                success: Color::from_rgb(72, 206, 162),
                warning: Color::from_rgb(242, 168, 84),
                danger: Color::from_rgb(238, 108, 92),
                chart_down: Color::from_rgb(56, 169, 232),
                chart_up: Color::from_rgb(242, 124, 98),
            },
            (ThemePreset::Mediterranean, ColorMode::Light) => Self {
                background: Color::from_rgb(240, 246, 252),
                surface: Color::from_rgb(225, 236, 247),
                surface_hover: Color::from_rgb(209, 225, 241),
                border: Color::from_rgba(18, 68, 114, 0.14),
                text_primary: Color::from_rgb(15, 34, 54),
                text_secondary: Color::from_rgb(78, 104, 130),
                accent: Color::from_rgb(18, 114, 184),
                accent_text: Color::from_rgb(248, 252, 255),
                success: Color::from_rgb(24, 146, 112),
                warning: Color::from_rgb(198, 124, 34),
                danger: Color::from_rgb(206, 76, 62),
                chart_down: Color::from_rgb(18, 114, 184),
                chart_up: Color::from_rgb(214, 92, 68),
            },

            // 3. Forest & Amber — Deep Pine Emerald & Warm Gold
            (ThemePreset::ForestAmber, ColorMode::Dark) => Self {
                background: Color::from_rgb(13, 24, 19),
                surface: Color::from_rgb(22, 38, 31),
                surface_hover: Color::from_rgb(33, 54, 44),
                border: Color::from_rgba(138, 214, 168, 0.15),
                text_primary: Color::from_rgb(240, 247, 242),
                text_secondary: Color::from_rgb(148, 176, 160),
                accent: Color::from_rgb(232, 174, 68),
                accent_text: Color::from_rgb(18, 24, 18),
                success: Color::from_rgb(86, 206, 138),
                warning: Color::from_rgb(232, 174, 68),
                danger: Color::from_rgb(226, 102, 90),
                chart_down: Color::from_rgb(86, 206, 138),
                chart_up: Color::from_rgb(232, 174, 68),
            },
            (ThemePreset::ForestAmber, ColorMode::Light) => Self {
                background: Color::from_rgb(242, 247, 243),
                surface: Color::from_rgb(228, 237, 230),
                surface_hover: Color::from_rgb(212, 226, 216),
                border: Color::from_rgba(24, 68, 44, 0.14),
                text_primary: Color::from_rgb(18, 36, 26),
                text_secondary: Color::from_rgb(80, 108, 92),
                accent: Color::from_rgb(36, 128, 78),
                accent_text: Color::from_rgb(248, 252, 249),
                success: Color::from_rgb(36, 128, 78),
                warning: Color::from_rgb(188, 126, 20),
                danger: Color::from_rgb(196, 68, 56),
                chart_down: Color::from_rgb(36, 128, 78),
                chart_up: Color::from_rgb(194, 126, 28),
            },

            // 4. Terracotta — Warm Espresso / Sand & Clay Red-Orange
            (ThemePreset::Terracotta, ColorMode::Dark) => Self {
                background: Color::from_rgb(26, 18, 16),
                surface: Color::from_rgb(41, 29, 25),
                surface_hover: Color::from_rgb(56, 40, 35),
                border: Color::from_rgba(244, 172, 142, 0.16),
                text_primary: Color::from_rgb(250, 243, 238),
                text_secondary: Color::from_rgb(188, 160, 148),
                accent: Color::from_rgb(228, 114, 78),
                accent_text: Color::from_rgb(24, 15, 12),
                success: Color::from_rgb(112, 196, 136),
                warning: Color::from_rgb(242, 182, 82),
                danger: Color::from_rgb(232, 92, 84),
                chart_down: Color::from_rgb(240, 168, 96),
                chart_up: Color::from_rgb(228, 114, 78),
            },
            (ThemePreset::Terracotta, ColorMode::Light) => Self {
                background: Color::from_rgb(250, 245, 240),
                surface: Color::from_rgb(240, 231, 222),
                surface_hover: Color::from_rgb(229, 217, 205),
                border: Color::from_rgba(104, 52, 34, 0.14),
                text_primary: Color::from_rgb(42, 26, 20),
                text_secondary: Color::from_rgb(122, 94, 82),
                accent: Color::from_rgb(194, 78, 46),
                accent_text: Color::from_rgb(255, 250, 246),
                success: Color::from_rgb(44, 136, 82),
                warning: Color::from_rgb(196, 126, 28),
                danger: Color::from_rgb(194, 58, 52),
                chart_down: Color::from_rgb(194, 118, 42),
                chart_up: Color::from_rgb(194, 78, 46),
            },

            // 5. Liquid Glass — iOS-inspired translucent crystal glass with high-contrast legibility
            (ThemePreset::LiquidGlass, ColorMode::Dark) => Self {
                background: Color::from_rgba(16, 22, 34, 0.80),
                surface: Color::from_rgba(30, 40, 58, 0.78),
                surface_hover: Color::from_rgba(46, 60, 86, 0.86),
                border: Color::from_rgba(210, 228, 255, 0.28),
                text_primary: Color::from_rgb(245, 249, 255),
                text_secondary: Color::from_rgb(168, 186, 212),
                accent: Color::from_rgb(104, 196, 255),
                accent_text: Color::from_rgb(12, 20, 32),
                success: Color::from_rgb(82, 224, 152),
                warning: Color::from_rgb(255, 198, 86),
                danger: Color::from_rgb(255, 108, 104),
                chart_down: Color::from_rgb(104, 196, 255),
                chart_up: Color::from_rgb(255, 178, 106),
            },
            (ThemePreset::LiquidGlass, ColorMode::Light) => Self {
                background: Color::from_rgba(228, 237, 248, 0.84),
                surface: Color::from_rgba(255, 255, 255, 0.78),
                surface_hover: Color::from_rgba(212, 225, 244, 0.88),
                border: Color::from_rgba(116, 146, 186, 0.36),
                text_primary: Color::from_rgb(16, 24, 38),
                text_secondary: Color::from_rgb(76, 92, 118),
                accent: Color::from_rgb(0, 122, 255),
                accent_text: Color::from_rgb(255, 255, 255),
                success: Color::from_rgb(28, 168, 98),
                warning: Color::from_rgb(212, 138, 24),
                danger: Color::from_rgb(218, 62, 58),
                chart_down: Color::from_rgb(0, 122, 255),
                chart_up: Color::from_rgb(232, 114, 52),
            },

            // 6. WinUI 3 (Fluent) — Windows 11 Acrylic Control Center & Icon Dock
            (ThemePreset::WinUI3, ColorMode::Dark) => Self {
                background: Color::from_rgba(26, 30, 36, 0.92),
                surface: Color::from_rgb(38, 43, 51),
                surface_hover: Color::from_rgb(52, 58, 68),
                border: Color::from_rgba(255, 255, 255, 0.088),
                text_primary: Color::from_rgb(245, 247, 250),
                text_secondary: Color::from_rgba(245, 247, 250, 0.68),
                accent: Color::from_rgb(140, 200, 255), // Windows 11 Fluent Sky Blue (#8CC8FF)
                accent_text: Color::from_rgb(16, 20, 26),
                success: Color::from_rgb(108, 203, 95),
                warning: Color::from_rgb(252, 225, 0),
                danger: Color::from_rgb(255, 153, 164),
                chart_down: Color::from_rgb(140, 200, 255),
                chart_up: Color::from_rgb(232, 141, 109),
            },
            (ThemePreset::WinUI3, ColorMode::Light) => Self {
                background: Color::from_rgba(243, 245, 248, 0.94),
                surface: Color::from_rgb(255, 255, 255),
                surface_hover: Color::from_rgb(236, 239, 244),
                border: Color::from_rgba(0, 0, 0, 0.085),
                text_primary: Color::from_rgb(22, 24, 28),
                text_secondary: Color::from_rgba(22, 24, 28, 0.62),
                accent: Color::from_rgb(0, 103, 192), // Windows 11 Fluent Blue (#0067C0)
                accent_text: Color::from_rgb(255, 255, 255),
                success: Color::from_rgb(15, 123, 15),
                warning: Color::from_rgb(157, 93, 0),
                danger: Color::from_rgb(196, 43, 28),
                chart_down: Color::from_rgb(0, 103, 192),
                chart_up: Color::from_rgb(206, 98, 56),
            },
        };

        if let Some(c) = custom.background.as_deref().and_then(Color::from_hex) {
            p.background = c;
        }
        if let Some(c) = custom.surface.as_deref().and_then(Color::from_hex) {
            p.surface = c;
        }
        if let Some(c) = custom.accent.as_deref().and_then(Color::from_hex) {
            p.accent = c;
        }
        if let Some(c) = custom.text_primary.as_deref().and_then(Color::from_hex) {
            p.text_primary = c;
        }
        if let Some(c) = custom.text_secondary.as_deref().and_then(Color::from_hex) {
            p.text_secondary = c;
        }
        if let Some(c) = custom.border.as_deref().and_then(Color::from_hex) {
            p.border = c;
        }

        if preset == ThemePreset::LiquidGlass {
            p.background = p.background.with_alpha((p.background.a * opacity.clamp(0.55, 1.0)).clamp(0.42, 0.88));
        } else {
            p.background = p.background.with_alpha(opacity.clamp(0.55, 1.0));
        }
        p
    }
}

pub const ACCENT_SWATCHES: [&str; 8] = [
    "#38A9E8", // Aegean Blue
    "#E4724E", // Terracotta
    "#E8AE44", // Warm Amber
    "#4AC986", // Emerald
    "#E5625C", // Crimson Coral
    "#28B8A6", // Sea Teal
    "#D49A6A", // Sand Gold
    "#EBEFF4", // Crisp Silver
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip_and_override() {
        let c = Color::from_hex("#38A9E8").unwrap();
        assert_eq!(c.to_hex(), "#38A9E8");
        let custom = CustomColors {
            accent: Some("#E4724E".to_string()),
            ..Default::default()
        };
        let p = ThemePalette::resolve(ThemePreset::Obsidian, ColorMode::Dark, 0.92, &custom);
        assert_eq!(p.accent.to_hex(), "#E4724E");
        assert!((p.background.a - 0.92).abs() < 0.001);
    }

    #[test]
    fn media_art_palette_maintains_legible_lyrics_contrast() {
        let bright_yellow = Color::from_rgb(250, 235, 60);
        let (_, lyrics_bg, _) = Color::media_art_palette(bright_yellow, true);
        assert!(lyrics_bg.luminance() < 0.45, "lyrics_bg should stay legible under white text");

        let deep_red = Color::from_rgb(190, 32, 48);
        let (card_bg, lyrics_bg2, accent) = Color::media_art_palette(deep_red, true);
        assert!(card_bg.r > card_bg.b);
        assert!(lyrics_bg2.r > lyrics_bg2.b);
        assert!(accent.r > accent.b);
    }

    #[test]
    fn liquid_glass_has_strong_text_surface_contrast() {
        let dark = ThemePalette::resolve(
            ThemePreset::LiquidGlass,
            ColorMode::Dark,
            0.95,
            &CustomColors::default(),
        );
        assert!(
            (dark.text_primary.luminance() - dark.surface.luminance()).abs() > 0.65,
            "Dark Liquid Glass must have crisp contrast between text and surface"
        );
        let light = ThemePalette::resolve(
            ThemePreset::LiquidGlass,
            ColorMode::Light,
            0.95,
            &CustomColors::default(),
        );
        assert!(
            (light.surface.luminance() - light.text_primary.luminance()).abs() > 0.65,
            "Light Liquid Glass must have crisp contrast between text and surface"
        );
    }

    #[test]
    fn winui3_theme_has_clean_contrast_in_both_modes() {
        let dark = ThemePalette::resolve(
            ThemePreset::WinUI3,
            ColorMode::Dark,
            0.92,
            &CustomColors::default(),
        );
        assert!(dark.text_primary.luminance() > 0.90);
        assert!(dark.accent.luminance() > 0.45);
        assert!(dark.accent_text.luminance() < 0.15);

        let light = ThemePalette::resolve(
            ThemePreset::WinUI3,
            ColorMode::Light,
            0.94,
            &CustomColors::default(),
        );
        assert!(light.text_primary.luminance() < 0.15);
        assert!(light.accent_text.luminance() > 0.90);
    }

    #[test]
    fn from_hex_handles_multibyte_utf8_without_panicking() {
        assert!(Color::from_hex("#ğğğ").is_none());
        assert!(Color::from_hex("#ağb1").is_none());
        assert!(Color::from_hex("şşşş").is_none());
        assert!(Color::from_hex("#38A9E8").is_some());
        assert!(Color::from_hex("#38A9E8FF").is_some());
    }
}

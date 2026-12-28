use limzshell_core::models::{
    AccentColorPreset, ShellBorderStyle, ShellShapeProfile, SurfaceThemePreset,
};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn from_hex(hex: u32, alpha: f32) -> Self {
        let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
        let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
        let b = (hex & 0xFF) as f32 / 255.0;
        Self { r, g, b, a: alpha }
    }

    pub const fn with_alpha(self, alpha: f32) -> Self {
        Self {
            r: self.r,
            g: self.g,
            b: self.b,
            a: self.a * alpha,
        }
    }

    pub const fn to_d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: self.r,
            g: self.g,
            b: self.b,
            a: self.a,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_light: bool,
    pub has_liquid_sheen: bool,
    pub has_cyber_grid: bool,
    pub surface_top: Rgba,
    pub surface_mid: Rgba,
    pub surface_bottom: Rgba,
    pub border: Rgba,
    pub specular_top: Rgba,
    pub inner_bottom_rim: Rgba,
    pub divider: Rgba,
    pub divider_zone: Rgba,
    pub well_bg: Rgba,
    pub card_bg: Rgba,
    pub card_border: Rgba,
    pub tile_active_bg: Rgba,
    pub tile_active_border: Rgba,
    pub input_bg: Rgba,
    pub input_border: Rgba,
    pub input_focus_border: Rgba,
    pub slider_track_bg: Rgba,
    pub slider_fill: Rgba,
    pub hover_bg: Rgba,
    pub pressed_bg: Rgba,
    pub interactive_bg: Rgba,
    pub text_primary: Rgba,
    pub text_body: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub text_on_accent: Rgba,
    pub accent: Rgba,
    pub accent_soft: Rgba,
    pub accent_border: Rgba,
    pub brightness_fill: Rgba,
    pub semantic_emerald: Rgba,
    pub semantic_emerald_soft: Rgba,
    pub semantic_ice: Rgba,
    pub semantic_ice_soft: Rgba,
    pub semantic_amber: Rgba,
    pub semantic_amber_soft: Rgba,
    pub semantic_crimson: Rgba,
    pub semantic_crimson_soft: Rgba,
    pub semantic_violet: Rgba,
    pub semantic_violet_soft: Rgba,
    pub shadow_outer: Rgba,
    pub shadow_inner: Rgba,
}

impl ThemePalette {
    pub fn resolve(
        theme: SurfaceThemePreset,
        accent_preset: AccentColorPreset,
        border_style: ShellBorderStyle,
    ) -> Self {
        let is_light = theme == SurfaceThemePreset::DaylightGlass;
        let crisp = border_style == ShellBorderStyle::Crisp;

        let (accent, accent_soft, accent_border) = if is_light {
            match accent_preset {
                AccentColorPreset::Indigo => (
                    Rgba::from_hex(0x4338CA, 1.0),
                    Rgba::from_hex(0x4338CA, 0.14),
                    Rgba::from_hex(0x4338CA, 0.40),
                ),
                AccentColorPreset::Emerald => (
                    Rgba::from_hex(0x047857, 1.0),
                    Rgba::from_hex(0x047857, 0.14),
                    Rgba::from_hex(0x047857, 0.40),
                ),
                AccentColorPreset::Amber => (
                    Rgba::from_hex(0xB45309, 1.0),
                    Rgba::from_hex(0xB45309, 0.14),
                    Rgba::from_hex(0xB45309, 0.40),
                ),
                AccentColorPreset::Rose => (
                    Rgba::from_hex(0xBE123C, 1.0),
                    Rgba::from_hex(0xBE123C, 0.14),
                    Rgba::from_hex(0xBE123C, 0.40),
                ),
                AccentColorPreset::Ice => (
                    Rgba::from_hex(0x0369A1, 1.0),
                    Rgba::from_hex(0x0369A1, 0.14),
                    Rgba::from_hex(0x0369A1, 0.40),
                ),
            }
        } else {
            match accent_preset {
                AccentColorPreset::Indigo => (
                    Rgba::from_hex(0x8B9DFF, 1.0),
                    Rgba::from_hex(0x8B9DFF, 0.18),
                    Rgba::from_hex(0x8B9DFF, 0.45),
                ),
                AccentColorPreset::Emerald => (
                    Rgba::from_hex(0x34D399, 1.0),
                    Rgba::from_hex(0x34D399, 0.18),
                    Rgba::from_hex(0x34D399, 0.45),
                ),
                AccentColorPreset::Amber => (
                    Rgba::from_hex(0xFBBF24, 1.0),
                    Rgba::from_hex(0xFBBF24, 0.18),
                    Rgba::from_hex(0xFBBF24, 0.45),
                ),
                AccentColorPreset::Rose => (
                    Rgba::from_hex(0xFB7185, 1.0),
                    Rgba::from_hex(0xFB7185, 0.18),
                    Rgba::from_hex(0xFB7185, 0.45),
                ),
                AccentColorPreset::Ice => (
                    Rgba::from_hex(0x38BDF8, 1.0),
                    Rgba::from_hex(0x38BDF8, 0.18),
                    Rgba::from_hex(0x38BDF8, 0.45),
                ),
            }
        };

        let (
            semantic_emerald,
            semantic_emerald_soft,
            semantic_ice,
            semantic_ice_soft,
            semantic_amber,
            semantic_amber_soft,
            semantic_crimson,
            semantic_crimson_soft,
            semantic_violet,
            semantic_violet_soft,
        ) = if is_light {
            (
                Rgba::from_hex(0x047857, 1.0),
                Rgba::from_hex(0x047857, 0.13),
                Rgba::from_hex(0x0369A1, 1.0),
                Rgba::from_hex(0x0369A1, 0.13),
                Rgba::from_hex(0xB45309, 1.0),
                Rgba::from_hex(0xB45309, 0.13),
                Rgba::from_hex(0xB91C1C, 1.0),
                Rgba::from_hex(0xB91C1C, 0.12),
                Rgba::from_hex(0x6D28D9, 1.0),
                Rgba::from_hex(0x6D28D9, 0.13),
            )
        } else {
            (
                Rgba::from_hex(0x34D399, 1.0),
                Rgba::from_hex(0x34D399, 0.16),
                Rgba::from_hex(0x38BDF8, 1.0),
                Rgba::from_hex(0x38BDF8, 0.16),
                Rgba::from_hex(0xFBBF24, 1.0),
                Rgba::from_hex(0xFBBF24, 0.16),
                Rgba::from_hex(0xF87171, 1.0),
                Rgba::from_hex(0xF87171, 0.16),
                Rgba::from_hex(0xA78BFA, 1.0),
                Rgba::from_hex(0xA78BFA, 0.16),
            )
        };

        let brightness_fill = if is_light {
            Rgba::from_hex(0xB45309, 1.0)
        } else {
            Rgba::from_hex(0xD9B675, 1.0)
        };
        let (
            tile_active_bg,
            tile_active_border,
            input_bg,
            input_border,
            input_focus_border,
            slider_track_bg,
            slider_fill,
        ) = if is_light {
            (
                Rgba::from_hex(0x0F172A, 0.085),
                Rgba::from_hex(0x0F172A, 0.16),
                Rgba::from_hex(0x0F172A, 0.055),
                Rgba::from_hex(0x0F172A, 0.14),
                Rgba::from_hex(0x0F172A, 0.30),
                Rgba::from_hex(0x0F172A, 0.13),
                Rgba::from_hex(0x1E293B, 1.0),
            )
        } else {
            (
                Rgba::from_hex(0xFFFFFF, 0.09),
                Rgba::from_hex(0xFFFFFF, 0.13),
                Rgba::from_hex(0xFFFFFF, 0.045),
                Rgba::from_hex(0xFFFFFF, 0.08),
                Rgba::from_hex(0xFFFFFF, 0.18),
                Rgba::from_hex(0xFFFFFF, 0.12),
                Rgba::from_hex(0xE8ECF2, 1.0),
            )
        };

        match theme {
            SurfaceThemePreset::Obsidian => Self {
                is_light: false,
                has_liquid_sheen: false,
                has_cyber_grid: false,
                surface_top: Rgba::from_hex(0x0B0C0F, 1.0),
                surface_mid: Rgba::from_hex(0x08090C, 1.0),
                surface_bottom: Rgba::from_hex(0x050608, 1.0),
                border: Rgba::from_hex(0xFFFFFF, if crisp { 0.18 } else { 0.075 }),
                specular_top: Rgba::from_hex(0xFFFFFF, if crisp { 0.12 } else { 0.04 }),
                inner_bottom_rim: Rgba::from_hex(0xFFFFFF, 0.0),
                divider: Rgba::from_hex(0xFFFFFF, if crisp { 0.12 } else { 0.065 }),
                divider_zone: Rgba::from_hex(0xFFFFFF, if crisp { 0.16 } else { 0.10 }),
                well_bg: Rgba::from_hex(0x020305, 0.76),
                card_bg: Rgba::from_hex(0xFFFFFF, 0.035),
                card_border: Rgba::from_hex(0xFFFFFF, if crisp { 0.13 } else { 0.065 }),
                tile_active_bg,
                tile_active_border,
                input_bg,
                input_border,
                input_focus_border,
                slider_track_bg,
                slider_fill,
                hover_bg: Rgba::from_hex(0xFFFFFF, 0.075),
                pressed_bg: Rgba::from_hex(0xFFFFFF, 0.14),
                interactive_bg: Rgba::from_hex(0xFFFFFF, 0.04),
                text_primary: Rgba::from_hex(0xF8FAFC, 1.0),
                text_body: Rgba::from_hex(0xCBD5E1, 1.0),
                text_secondary: Rgba::from_hex(0x949BA8, 1.0),
                text_muted: Rgba::from_hex(0x646B78, 1.0),
                text_on_accent: Rgba::from_hex(0x040507, 1.0),
                accent,
                accent_soft,
                accent_border,
                brightness_fill,
                semantic_emerald,
                semantic_emerald_soft,
                semantic_ice,
                semantic_ice_soft,
                semantic_amber,
                semantic_amber_soft,
                semantic_crimson,
                semantic_crimson_soft,
                semantic_violet,
                semantic_violet_soft,
                shadow_outer: Rgba::from_hex(0x000000, 0.26),
                shadow_inner: Rgba::from_hex(0x000000, 0.40),
            },
            SurfaceThemePreset::LiquidGlass => Self {
                is_light: false,
                has_liquid_sheen: true,
                has_cyber_grid: false,
                surface_top: Rgba::from_hex(0x161C28, 0.78),
                surface_mid: Rgba::from_hex(0x0D121C, 0.82),
                surface_bottom: Rgba::from_hex(0x080C14, 0.86),
                border: Rgba::from_hex(0xFFFFFF, if crisp { 0.42 } else { 0.24 }),
                specular_top: Rgba::from_hex(0xFFFFFF, if crisp { 0.50 } else { 0.34 }),
                inner_bottom_rim: Rgba::from_hex(0xFFFFFF, if crisp { 0.16 } else { 0.08 }),
                divider: Rgba::from_hex(0xFFFFFF, if crisp { 0.20 } else { 0.12 }),
                divider_zone: Rgba::from_hex(0xFFFFFF, if crisp { 0.28 } else { 0.18 }),
                well_bg: Rgba::from_hex(0x050910, 0.62),
                card_bg: Rgba::from_hex(0xFFFFFF, 0.055),
                card_border: Rgba::from_hex(0xFFFFFF, if crisp { 0.22 } else { 0.12 }),
                tile_active_bg,
                tile_active_border,
                input_bg,
                input_border,
                input_focus_border,
                slider_track_bg,
                slider_fill,
                hover_bg: Rgba::from_hex(0xFFFFFF, 0.12),
                pressed_bg: Rgba::from_hex(0xFFFFFF, 0.20),
                interactive_bg: Rgba::from_hex(0xFFFFFF, 0.08),
                text_primary: Rgba::from_hex(0xF8FAFC, 1.0),
                text_body: Rgba::from_hex(0xE2E8F0, 1.0),
                text_secondary: Rgba::from_hex(0xC0CCDE, 1.0),
                text_muted: Rgba::from_hex(0x93A3BA, 1.0),
                text_on_accent: Rgba::from_hex(0x040507, 1.0),
                accent,
                accent_soft,
                accent_border,
                brightness_fill,
                semantic_emerald,
                semantic_emerald_soft,
                semantic_ice,
                semantic_ice_soft,
                semantic_amber,
                semantic_amber_soft,
                semantic_crimson,
                semantic_crimson_soft,
                semantic_violet,
                semantic_violet_soft,
                shadow_outer: Rgba::from_hex(0x000000, 0.22),
                shadow_inner: Rgba::from_hex(0x000000, 0.34),
            },
            SurfaceThemePreset::DaylightGlass => Self {
                is_light: true,
                has_liquid_sheen: true,
                has_cyber_grid: false,
                surface_top: Rgba::from_hex(0xF6F8FC, 0.93),
                surface_mid: Rgba::from_hex(0xEEF3FA, 0.94),
                surface_bottom: Rgba::from_hex(0xE6ECF6, 0.95),
                border: Rgba::from_hex(0x0F172A, if crisp { 0.30 } else { 0.15 }),
                specular_top: Rgba::from_hex(0xFFFFFF, if crisp { 1.0 } else { 0.92 }),
                inner_bottom_rim: Rgba::from_hex(0x0F172A, if crisp { 0.14 } else { 0.06 }),
                divider: Rgba::from_hex(0x0F172A, if crisp { 0.18 } else { 0.10 }),
                divider_zone: Rgba::from_hex(0x0F172A, if crisp { 0.26 } else { 0.16 }),
                well_bg: Rgba::from_hex(0x0F172A, 0.08),
                card_bg: Rgba::from_hex(0x0F172A, 0.038),
                card_border: Rgba::from_hex(0x0F172A, if crisp { 0.18 } else { 0.10 }),
                tile_active_bg,
                tile_active_border,
                input_bg,
                input_border,
                input_focus_border,
                slider_track_bg,
                slider_fill,
                hover_bg: Rgba::from_hex(0x0F172A, 0.075),
                pressed_bg: Rgba::from_hex(0x0F172A, 0.13),
                interactive_bg: Rgba::from_hex(0x0F172A, 0.045),
                text_primary: Rgba::from_hex(0x0F172A, 1.0),
                text_body: Rgba::from_hex(0x1E293B, 1.0),
                text_secondary: Rgba::from_hex(0x475569, 1.0),
                text_muted: Rgba::from_hex(0x526074, 1.0),
                text_on_accent: Rgba::from_hex(0xFFFFFF, 1.0),
                accent,
                accent_soft,
                accent_border,
                brightness_fill,
                semantic_emerald,
                semantic_emerald_soft,
                semantic_ice,
                semantic_ice_soft,
                semantic_amber,
                semantic_amber_soft,
                semantic_crimson,
                semantic_crimson_soft,
                semantic_violet,
                semantic_violet_soft,
                shadow_outer: Rgba::from_hex(0x0F172A, 0.14),
                shadow_inner: Rgba::from_hex(0x0F172A, 0.20),
            },
            SurfaceThemePreset::CyberHud => Self {
                is_light: false,
                has_liquid_sheen: false,
                has_cyber_grid: true,
                surface_top: Rgba::from_hex(0x04060D, 1.0),
                surface_mid: Rgba::from_hex(0x070B16, 1.0),
                surface_bottom: Rgba::from_hex(0x050811, 1.0),
                border: if crisp { accent } else { accent_border },
                specular_top: if crisp { accent } else { accent_border },
                inner_bottom_rim: Rgba::from_hex(0xFFFFFF, 0.05),
                divider: Rgba::from_hex(0x94A3B8, if crisp { 0.20 } else { 0.12 }),
                divider_zone: Rgba::from_hex(0x94A3B8, if crisp { 0.28 } else { 0.16 }),
                well_bg: Rgba::from_hex(0x02040A, 0.86),
                card_bg: Rgba::from_hex(0xFFFFFF, 0.03),
                card_border: Rgba::from_hex(0x94A3B8, if crisp { 0.22 } else { 0.12 }),
                tile_active_bg,
                tile_active_border,
                input_bg,
                input_border,
                input_focus_border,
                slider_track_bg,
                slider_fill,
                hover_bg: Rgba::from_hex(0xFFFFFF, 0.07),
                pressed_bg: Rgba::from_hex(0xFFFFFF, 0.14),
                interactive_bg: Rgba::from_hex(0xFFFFFF, 0.045),
                text_primary: Rgba::from_hex(0xF8FAFC, 1.0),
                text_body: Rgba::from_hex(0xCBD5E1, 1.0),
                text_secondary: Rgba::from_hex(0x94A3B8, 1.0),
                text_muted: Rgba::from_hex(0x64748B, 1.0),
                text_on_accent: Rgba::from_hex(0x040507, 1.0),
                accent,
                accent_soft,
                accent_border,
                brightness_fill,
                semantic_emerald,
                semantic_emerald_soft,
                semantic_ice,
                semantic_ice_soft,
                semantic_amber,
                semantic_amber_soft,
                semantic_crimson,
                semantic_crimson_soft,
                semantic_violet,
                semantic_violet_soft,
                shadow_outer: Rgba::from_hex(0x000000, 0.28),
                shadow_inner: Rgba::from_hex(0x000000, 0.44),
            },
            SurfaceThemePreset::WarmStudio => Self {
                is_light: false,
                has_liquid_sheen: false,
                has_cyber_grid: false,
                surface_top: Rgba::from_hex(0x1B1917, 1.0),
                surface_mid: Rgba::from_hex(0x141210, 1.0),
                surface_bottom: Rgba::from_hex(0x0F0E0C, 1.0),
                border: Rgba::from_hex(0xEDE4D3, if crisp { 0.26 } else { 0.12 }),
                specular_top: Rgba::from_hex(0xEDE4D3, if crisp { 0.24 } else { 0.12 }),
                inner_bottom_rim: Rgba::from_hex(0xEDE4D3, 0.0),
                divider: Rgba::from_hex(0xEDE4D3, if crisp { 0.16 } else { 0.09 }),
                divider_zone: Rgba::from_hex(0xEDE4D3, if crisp { 0.22 } else { 0.13 }),
                well_bg: Rgba::from_hex(0x0A0806, 0.80),
                card_bg: Rgba::from_hex(0xEDE4D3, 0.038),
                card_border: Rgba::from_hex(0xEDE4D3, if crisp { 0.18 } else { 0.09 }),
                tile_active_bg: Rgba::from_hex(0xEDE4D3, 0.10),
                tile_active_border: Rgba::from_hex(0xEDE4D3, 0.16),
                input_bg: Rgba::from_hex(0xEDE4D3, 0.05),
                input_border: Rgba::from_hex(0xEDE4D3, 0.10),
                input_focus_border: Rgba::from_hex(0xEDE4D3, 0.22),
                slider_track_bg: Rgba::from_hex(0xEDE4D3, 0.14),
                slider_fill: Rgba::from_hex(0xEDE4D3, 1.0),
                hover_bg: Rgba::from_hex(0xEDE4D3, 0.08),
                pressed_bg: Rgba::from_hex(0xEDE4D3, 0.15),
                interactive_bg: Rgba::from_hex(0xEDE4D3, 0.045),
                text_primary: Rgba::from_hex(0xEDE4D3, 1.0),
                text_body: Rgba::from_hex(0xD6C7B2, 1.0),
                text_secondary: Rgba::from_hex(0xBFA98A, 1.0),
                text_muted: Rgba::from_hex(0x8C7A63, 1.0),
                text_on_accent: Rgba::from_hex(0x0F0E0C, 1.0),
                accent,
                accent_soft,
                accent_border,
                brightness_fill,
                semantic_emerald,
                semantic_emerald_soft,
                semantic_ice,
                semantic_ice_soft,
                semantic_amber,
                semantic_amber_soft,
                semantic_crimson,
                semantic_crimson_soft,
                semantic_violet,
                semantic_violet_soft,
                shadow_outer: Rgba::from_hex(0x080502, 0.26),
                shadow_inner: Rgba::from_hex(0x080502, 0.40),
            },
        }
    }

    pub fn load_fill(&self, percent: f32) -> Rgba {
        if percent >= 88.0 {
            self.semantic_crimson
        } else if percent >= 70.0 {
            self.semantic_amber
        } else {
            self.accent
        }
    }

    pub fn pomo_cta_fill(&self, tone: Rgba, hovered: bool, pressed: bool) -> Rgba {
        let alpha = if self.is_light {
            if pressed {
                0.12
            } else if hovered {
                0.22
            } else {
                0.15
            }
        } else if pressed {
            0.14
        } else if hovered {
            0.28
        } else {
            0.20
        };
        tone.with_alpha(alpha)
    }

    pub fn pomo_cta_border(&self, tone: Rgba) -> Rgba {
        tone.with_alpha(if self.is_light { 0.45 } else { 0.50 })
    }

    pub fn control_radius(shape: ShellShapeProfile) -> f32 {
        match shape {
            ShellShapeProfile::Pill => 10.0,
            ShellShapeProfile::Squircle => 8.0,
            ShellShapeProfile::Sharp => 5.0,
        }
    }

    pub fn small_radius(shape: ShellShapeProfile) -> f32 {
        match shape {
            ShellShapeProfile::Pill => 8.0,
            ShellShapeProfile::Squircle => 6.0,
            ShellShapeProfile::Sharp => 4.0,
        }
    }
}

pub fn cycle_surface_theme(current: SurfaceThemePreset) -> SurfaceThemePreset {
    match current {
        SurfaceThemePreset::Obsidian => SurfaceThemePreset::LiquidGlass,
        SurfaceThemePreset::LiquidGlass => SurfaceThemePreset::DaylightGlass,
        SurfaceThemePreset::DaylightGlass => SurfaceThemePreset::CyberHud,
        SurfaceThemePreset::CyberHud => SurfaceThemePreset::WarmStudio,
        SurfaceThemePreset::WarmStudio => SurfaceThemePreset::Obsidian,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linearize(channel: f32) -> f32 {
        if channel <= 0.03928 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    }

    fn relative_luminance(c: Rgba) -> f32 {
        0.2126 * linearize(c.r) + 0.7152 * linearize(c.g) + 0.0722 * linearize(c.b)
    }

    fn contrast_ratio(fg: Rgba, bg: Rgba) -> f32 {
        let l1 = relative_luminance(fg);
        let l2 = relative_luminance(bg);
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    fn composite_over(fg: Rgba, bg: Rgba) -> Rgba {
        let a = fg.a.clamp(0.0, 1.0);
        Rgba {
            r: fg.r * a + bg.r * (1.0 - a),
            g: fg.g * a + bg.g * (1.0 - a),
            b: fg.b * a + bg.b * (1.0 - a),
            a: 1.0,
        }
    }

    #[test]
    fn all_five_themes_and_accents_meet_wcag_aa_contrast_standards() {
        let themes = [
            SurfaceThemePreset::Obsidian,
            SurfaceThemePreset::LiquidGlass,
            SurfaceThemePreset::DaylightGlass,
            SurfaceThemePreset::CyberHud,
            SurfaceThemePreset::WarmStudio,
        ];
        let accents = [
            AccentColorPreset::Indigo,
            AccentColorPreset::Emerald,
            AccentColorPreset::Amber,
            AccentColorPreset::Rose,
            AccentColorPreset::Ice,
        ];

        for theme in themes {
            for accent in accents {
                let p = ThemePalette::resolve(theme, accent, ShellBorderStyle::Subtle);
                let c_primary = contrast_ratio(p.text_primary, p.surface_mid);
                let c_body = contrast_ratio(p.text_body, p.surface_mid);
                let c_secondary = contrast_ratio(p.text_secondary, p.surface_mid);
                let c_accent = contrast_ratio(p.accent, p.surface_mid);

                assert!(
                    c_primary >= 7.0,
                    "{theme:?}/{accent:?} primary contrast too low: {c_primary:.2}"
                );
                assert!(
                    c_body >= 6.0,
                    "{theme:?}/{accent:?} body contrast too low: {c_body:.2}"
                );
                assert!(
                    c_secondary >= 4.5,
                    "{theme:?}/{accent:?} secondary contrast below WCAG AA: {c_secondary:.2}"
                );
                assert!(
                    c_accent >= 4.5,
                    "{theme:?}/{accent:?} accent contrast below WCAG AA: {c_accent:.2}"
                );

                for (name, tone, soft) in [
                    ("focus-accent", p.accent, p.accent_soft),
                    ("short-emerald", p.semantic_emerald, p.semantic_emerald_soft),
                    ("long-ice", p.semantic_ice, p.semantic_ice_soft),
                    ("paused-amber", p.semantic_amber, p.semantic_amber_soft),
                    ("crit-crimson", p.semantic_crimson, p.semantic_crimson_soft),
                    ("sleep-violet", p.semantic_violet, p.semantic_violet_soft),
                    ("brightness-fill", p.brightness_fill, p.semantic_amber_soft),
                    ("load-low", p.load_fill(25.0), p.accent_soft),
                    ("load-warn", p.load_fill(75.0), p.semantic_amber_soft),
                    ("load-crit", p.load_fill(92.0), p.semantic_crimson_soft),
                ] {
                    let c_tone = contrast_ratio(tone, p.surface_mid);
                    assert!(
                        c_tone >= 4.5,
                        "{theme:?}/{accent:?} {name} contrast below WCAG AA: {c_tone:.2}"
                    );
                    let badge_bg = composite_over(soft, p.surface_mid);
                    let c_badge = contrast_ratio(tone, badge_bg);
                    assert!(
                        c_badge >= 3.5,
                        "{theme:?}/{accent:?} {name} soft-badge icon contrast too low: {c_badge:.2}"
                    );
                    let cta_bg = composite_over(p.pomo_cta_fill(tone, false, false), p.surface_mid);
                    let c_cta = contrast_ratio(p.text_primary, cta_bg);
                    assert!(
                        c_cta >= 4.5,
                        "{theme:?}/{accent:?} {name} CTA label contrast below WCAG AA: {c_cta:.2}"
                    );
                }

                let card_bg = composite_over(p.card_bg, p.surface_mid);
                let c_card_primary = contrast_ratio(p.text_primary, card_bg);
                let c_card_secondary = contrast_ratio(p.text_secondary, card_bg);
                assert!(
                    c_card_primary >= 7.0,
                    "{theme:?}/{accent:?} card primary contrast too low: {c_card_primary:.2}"
                );
                assert!(
                    c_card_secondary >= 4.5,
                    "{theme:?}/{accent:?} card secondary contrast below WCAG AA: {c_card_secondary:.2}"
                );
            }
        }
    }

    #[test]
    fn cycle_theme_covers_all_variants() {
        let mut t = SurfaceThemePreset::Obsidian;
        let mut seen = Vec::new();
        for _ in 0..5 {
            seen.push(t);
            t = cycle_surface_theme(t);
        }
        assert_eq!(t, SurfaceThemePreset::Obsidian);
        assert_eq!(seen.len(), 5);
    }
}

use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

pub const CANVAS_WIDTH: f32 = 460.0;
pub const CANVAS_HEIGHT: f32 = 190.0;
pub const TOP_MARGIN: f32 = 4.0;
pub const PILL_TOP_INSET: f32 = 2.0;

pub const IDLE_HEIGHT: f32 = 34.0;
pub const IDLE_RADIUS: f32 = 17.0;
pub const IDLE_MIN_WIDTH: f32 = 186.0;
pub const IDLE_MAX_WIDTH: f32 = 360.0;

pub const EXPANDED_WIDTH: f32 = 420.0;
pub const EXPANDED_HEIGHT: f32 = 148.0;
pub const EXPANDED_RADIUS: f32 = 26.0;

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

pub const OBSIDIAN_TOP: Rgba = Rgba::from_hex(0x0D0E12, 1.0);
pub const OBSIDIAN_MID: Rgba = Rgba::from_hex(0x07080B, 1.0);
pub const OBSIDIAN_BOTTOM: Rgba = Rgba::from_hex(0x040507, 1.0);
pub const RIM_BORDER: Rgba = Rgba::from_hex(0xFFFFFF, 0.14);
pub const SPECULAR_TOP: Rgba = Rgba::from_hex(0xFFFFFF, 0.11);
pub const HAIRLINE_DIVIDER: Rgba = Rgba::from_hex(0xFFFFFF, 0.08);
pub const ACCENT_INDIGO: Rgba = Rgba::from_hex(0x8B9DFF, 1.0);

pub const TEXT_PRIMARY: Rgba = Rgba::from_hex(0xF8FAFC, 1.0);
pub const TEXT_BODY: Rgba = Rgba::from_hex(0xCBD5E1, 1.0);
pub const TEXT_SECONDARY: Rgba = Rgba::from_hex(0x949BA8, 1.0);
pub const TEXT_MUTED: Rgba = Rgba::from_hex(0x646B78, 1.0);

pub const SURFACE_WELL: Rgba = Rgba::from_hex(0x020305, 0.78);
pub const SURFACE_HOVER: Rgba = Rgba::from_hex(0xFFFFFF, 0.08);
pub const SURFACE_PRESSED: Rgba = Rgba::from_hex(0xFFFFFF, 0.15);
pub const PRIMARY_BTN_BG: Rgba = Rgba::from_hex(0x8B9DFF, 0.20);
pub const PRIMARY_BTN_HOVER: Rgba = Rgba::from_hex(0x8B9DFF, 0.30);
pub const PRIMARY_BTN_PRESSED: Rgba = Rgba::from_hex(0x8B9DFF, 0.42);
pub const SHADOW_OUTER: Rgba = Rgba::from_hex(0x000000, 0.26);
pub const SHADOW_INNER: Rgba = Rgba::from_hex(0x000000, 0.38);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_hex_parses_obsidian_and_indigo_tokens_accurately() {
        assert!((OBSIDIAN_TOP.r - (0x0D as f32 / 255.0)).abs() < 1e-5);
        assert!((OBSIDIAN_TOP.g - (0x0E as f32 / 255.0)).abs() < 1e-5);
        assert!((OBSIDIAN_TOP.b - (0x12 as f32 / 255.0)).abs() < 1e-5);
        assert!((OBSIDIAN_TOP.a - 1.0).abs() < 1e-5);

        assert!((ACCENT_INDIGO.r - (0x8B as f32 / 255.0)).abs() < 1e-5);
        assert!((ACCENT_INDIGO.g - (0x9D as f32 / 255.0)).abs() < 1e-5);
        assert!((ACCENT_INDIGO.b - 1.0).abs() < 1e-5);

        let d2d = RIM_BORDER.to_d2d();
        assert!((d2d.r - 1.0).abs() < 1e-5);
        assert!((d2d.a - 0.14).abs() < 1e-5);

        let faded = TEXT_PRIMARY.with_alpha(0.5).to_d2d();
        assert!((faded.a - 0.5).abs() < 1e-5);
    }
}

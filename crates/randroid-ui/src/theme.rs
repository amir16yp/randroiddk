/// Straight (non-premultiplied) RGBA in 0..=1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color(pub [f32; 4]);

impl Color {
    pub const fn hex(rgb: u32) -> Self {
        Self([
            ((rgb >> 16) & 0xff) as f32 / 255.0,
            ((rgb >> 8) & 0xff) as f32 / 255.0,
            (rgb & 0xff) as f32 / 255.0,
            1.0,
        ])
    }

    /// From 0..=255 channels.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 1.0)
    }

    /// As [`Color::rgb`], with opacity in 0..=1.
    pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a])
    }

    /// Hue in degrees (wraps), saturation and lightness in 0..=1.
    pub fn hsl(hue: f32, saturation: f32, lightness: f32) -> Self {
        Self::hsla(hue, saturation, lightness, 1.0)
    }

    /// As [`Color::hsl`], with opacity in 0..=1.
    pub fn hsla(hue: f32, saturation: f32, lightness: f32, a: f32) -> Self {
        let (s, l) = (saturation.clamp(0.0, 1.0), lightness.clamp(0.0, 1.0));
        let amplitude = s * l.min(1.0 - l);
        let channel = |n: f32| {
            let k = (n + hue.rem_euclid(360.0) / 30.0) % 12.0;
            l - amplitude * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
        };
        Self([channel(0.0), channel(8.0), channel(4.0), a.clamp(0.0, 1.0)])
    }

    pub fn alpha(mut self, a: f32) -> Self {
        self.0[3] = a;
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    /// Decides the system bar icon colour.
    pub dark: bool,
    pub background: Color,
    pub surface: Color,
    pub outline: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub track: Color,
    pub shadow: Color,
}

impl Theme {
    pub const fn light() -> Self {
        Self {
            dark: false,
            background: Color::hex(0xf5f6fa),
            surface: Color::hex(0xffffff),
            outline: Color::hex(0xe3e5ee),
            text: Color::hex(0x171a26),
            muted: Color::hex(0x646a7e),
            accent: Color::hex(0x4f5dff),
            on_accent: Color::hex(0xffffff),
            track: Color::hex(0xdfe1ec),
            shadow: Color([0.1, 0.12, 0.25, 0.10]),
        }
    }

    pub const fn dark() -> Self {
        Self {
            dark: true,
            background: Color::hex(0x0e1017),
            surface: Color::hex(0x181b26),
            outline: Color::hex(0x282c3b),
            text: Color::hex(0xeceef6),
            muted: Color::hex(0x969cb2),
            accent: Color::hex(0x7b86ff),
            on_accent: Color::hex(0x0b0d18),
            track: Color::hex(0x2c3041),
            shadow: Color([0.0, 0.0, 0.0, 0.35]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(c: Color) -> [u8; 4] {
        c.0.map(|v| (v * 255.0).round() as u8)
    }

    #[test]
    fn rgb_matches_hex() {
        assert_eq!(Color::rgb(0x4f, 0x5d, 0xff), Color::hex(0x4f5dff));
        assert_eq!(bytes(Color::rgba(1, 2, 3, 0.0)), [1, 2, 3, 0]);
    }

    #[test]
    fn hsl_converts_and_wraps() {
        assert_eq!(bytes(Color::hsl(0.0, 1.0, 0.5)), [255, 0, 0, 255]);
        assert_eq!(bytes(Color::hsl(120.0, 1.0, 0.25)), [0, 128, 0, 255]);
        assert_eq!(bytes(Color::hsl(240.0, 1.0, 0.5)), [0, 0, 255, 255]);
        assert_eq!(bytes(Color::hsl(210.0, 0.0, 1.0)), [255, 255, 255, 255]);
        assert_eq!(Color::hsl(-120.0, 1.0, 0.5), Color::hsl(240.0, 1.0, 0.5));
    }
}

//! Color representation and Manim-compatible color palette.

use bytemuck::{Pod, Zeroable};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ColorError {
    #[error("invalid hex color '{0}': expected #RGB, #RGBA, #RRGGBB, or #RRGGBBAA")]
    InvalidHex(String),
}

/// RGBA color stored in linear/sRGB-normalized f32 components `[0.0, 1.0]`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    pub fn from_rgba8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    pub fn from_rgb8(r: u8, g: u8, b: u8) -> Self {
        Self::from_rgba8(r, g, b, 255)
    }

    /// Parses `#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA` (leading `#` optional).
    pub fn from_hex(hex: &str) -> Result<Self, ColorError> {
        let s = hex.strip_prefix('#').unwrap_or(hex);
        let parse_byte = |pair: &str| -> Result<u8, ColorError> {
            u8::from_str_radix(pair, 16).map_err(|_| ColorError::InvalidHex(hex.to_string()))
        };
        let expand_nibble = |n: u8| -> Result<u8, ColorError> {
            let v = match n {
                b'0'..=b'9' => n - b'0',
                b'a'..=b'f' => n - b'a' + 10,
                b'A'..=b'F' => n - b'A' + 10,
                _ => return Err(ColorError::InvalidHex(hex.to_string())),
            };
            Ok(v * 17)
        };
        match s.len() {
            3 => {
                let b = s.as_bytes();
                Ok(Self::from_rgb8(
                    expand_nibble(b[0])?,
                    expand_nibble(b[1])?,
                    expand_nibble(b[2])?,
                ))
            }
            4 => {
                let b = s.as_bytes();
                Ok(Self::from_rgba8(
                    expand_nibble(b[0])?,
                    expand_nibble(b[1])?,
                    expand_nibble(b[2])?,
                    expand_nibble(b[3])?,
                ))
            }
            6 => Ok(Self::from_rgb8(
                parse_byte(&s[0..2])?,
                parse_byte(&s[2..4])?,
                parse_byte(&s[4..6])?,
            )),
            8 => Ok(Self::from_rgba8(
                parse_byte(&s[0..2])?,
                parse_byte(&s[2..4])?,
                parse_byte(&s[4..6])?,
                parse_byte(&s[6..8])?,
            )),
            _ => Err(ColorError::InvalidHex(hex.to_string())),
        }
    }

    pub const fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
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

    pub fn lighten(self, factor: f32) -> Self {
        self.lerp(WHITE.with_alpha(self.a), factor)
    }

    pub fn darken(self, factor: f32) -> Self {
        self.lerp(BLACK.with_alpha(self.a), factor)
    }

    /// Converts sRGB component to linear space for GPU shader lighting/blending.
    pub fn to_linear_array(self) -> [f32; 4] {
        fn srgb_to_linear(c: f32) -> f32 {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        [
            srgb_to_linear(self.r),
            srgb_to_linear(self.g),
            srgb_to_linear(self.b),
            self.a,
        ]
    }

    pub fn to_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }
}

impl Default for Color {
    fn default() -> Self {
        WHITE
    }
}

// Manim Community Edition canonical palette
pub const WHITE: Color = Color::rgb(1.0, 1.0, 1.0);
pub const BLACK: Color = Color::rgb(0.0, 0.0, 0.0);
pub const TRANSPARENT: Color = Color::rgba(0.0, 0.0, 0.0, 0.0);

pub const GRAY_A: Color = Color::rgb(0.867, 0.867, 0.867);
pub const GRAY_B: Color = Color::rgb(0.733, 0.733, 0.733);
pub const GRAY_C: Color = Color::rgb(0.533, 0.533, 0.533);
pub const GRAY_D: Color = Color::rgb(0.267, 0.267, 0.267);
pub const GRAY_E: Color = Color::rgb(0.133, 0.133, 0.133);
pub const GRAY: Color = GRAY_C;
pub const LIGHT_GRAY: Color = GRAY_B;
pub const DARK_GRAY: Color = GRAY_D;
pub const DARKER_GRAY: Color = GRAY_E;
pub const BG_DARK: Color = Color::rgb(0.055, 0.067, 0.098);

pub const BLUE_A: Color = Color::rgb(0.780, 0.914, 0.945); // #C7E9F1
pub const BLUE_B: Color = Color::rgb(0.612, 0.863, 0.922); // #9CDCEB
pub const BLUE_C: Color = Color::rgb(0.345, 0.769, 0.867); // #58C4DD
pub const BLUE_D: Color = Color::rgb(0.161, 0.671, 0.792); // #29ABCA
pub const BLUE_E: Color = Color::rgb(0.110, 0.459, 0.541); // #1C758A
pub const BLUE: Color = BLUE_C;

pub const TEAL_A: Color = Color::rgb(0.675, 0.918, 0.843);
pub const TEAL_B: Color = Color::rgb(0.463, 0.867, 0.753);
pub const TEAL_C: Color = Color::rgb(0.361, 0.816, 0.702);
pub const TEAL_D: Color = Color::rgb(0.271, 0.757, 0.643);
pub const TEAL_E: Color = Color::rgb(0.286, 0.659, 0.561);
pub const TEAL: Color = TEAL_C;

pub const GREEN_A: Color = Color::rgb(0.788, 0.886, 0.682);
pub const GREEN_B: Color = Color::rgb(0.651, 0.812, 0.549);
pub const GREEN_C: Color = Color::rgb(0.514, 0.757, 0.404);
pub const GREEN_D: Color = Color::rgb(0.467, 0.690, 0.365);
pub const GREEN_E: Color = Color::rgb(0.412, 0.612, 0.322);
pub const GREEN: Color = GREEN_C;

pub const YELLOW_A: Color = Color::rgb(1.000, 0.945, 0.714);
pub const YELLOW_B: Color = Color::rgb(1.000, 0.918, 0.580);
pub const YELLOW_C: Color = Color::rgb(1.000, 1.000, 0.000);
pub const YELLOW_D: Color = Color::rgb(0.957, 0.827, 0.271);
pub const YELLOW_E: Color = Color::rgb(0.910, 0.757, 0.110);
pub const YELLOW: Color = YELLOW_C;

pub const GOLD_A: Color = Color::rgb(0.969, 0.780, 0.592);
pub const GOLD_B: Color = Color::rgb(0.976, 0.718, 0.459);
pub const GOLD_C: Color = Color::rgb(0.941, 0.675, 0.373);
pub const GOLD_D: Color = Color::rgb(0.882, 0.631, 0.345);
pub const GOLD_E: Color = Color::rgb(0.780, 0.553, 0.275);
pub const GOLD: Color = GOLD_C;

pub const RED_A: Color = Color::rgb(0.969, 0.631, 0.612);
pub const RED_B: Color = Color::rgb(1.000, 0.502, 0.502);
pub const RED_C: Color = Color::rgb(0.988, 0.384, 0.333);
pub const RED_D: Color = Color::rgb(0.902, 0.353, 0.306);
pub const RED_E: Color = Color::rgb(0.812, 0.314, 0.267);
pub const RED: Color = RED_C;

pub const MAROON_A: Color = Color::rgb(0.925, 0.671, 0.757);
pub const MAROON_B: Color = Color::rgb(0.925, 0.573, 0.690);
pub const MAROON_C: Color = Color::rgb(0.773, 0.373, 0.451);
pub const MAROON_D: Color = Color::rgb(0.635, 0.302, 0.380);
pub const MAROON_E: Color = Color::rgb(0.580, 0.259, 0.310);
pub const MAROON: Color = MAROON_C;

pub const PURPLE_A: Color = Color::rgb(0.792, 0.639, 0.910);
pub const PURPLE_B: Color = Color::rgb(0.694, 0.537, 0.776);
pub const PURPLE_C: Color = Color::rgb(0.604, 0.447, 0.675);
pub const PURPLE_D: Color = Color::rgb(0.443, 0.333, 0.510);
pub const PURPLE_E: Color = Color::rgb(0.392, 0.255, 0.447);
pub const PURPLE: Color = PURPLE_C;

pub const PINK: Color = Color::rgb(0.820, 0.278, 0.714);
pub const LIGHT_PINK: Color = Color::rgb(0.957, 0.651, 0.804);
pub const ORANGE: Color = Color::rgb(1.000, 0.525, 0.184);
pub const LIGHT_BROWN: Color = Color::rgb(0.800, 0.522, 0.247);
pub const DARK_BROWN: Color = Color::rgb(0.545, 0.271, 0.075);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parsing() {
        assert_eq!(Color::from_hex("#58C4DD").unwrap(), Color::from_rgb8(0x58, 0xC4, 0xDD));
        assert_eq!(Color::from_hex("fff").unwrap(), WHITE);
        assert_eq!(Color::from_hex("#00000080").unwrap().a, 128.0 / 255.0);
        assert!(Color::from_hex("#GGGGGG").is_err());
        assert!(Color::from_hex("12345").is_err());
    }
}

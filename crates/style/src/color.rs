/// `0xRRGGBBAA`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Color(pub u32);

impl Color {
    pub const WHITE: Self = Self(0xffff_ffff);

    /// `#rgb`、`#rrggbb`、`#rrggbbaa`。
    pub fn parse(s: &str) -> Option<Self> {
        let hex = s.trim().strip_prefix('#').filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))?;
        let value = u32::from_str_radix(hex, 16).ok()?;
        match hex.len() {
            3 => {
                let wide = |shift: u32| (value >> shift & 0xF) * 0x11;
                Some(Self(wide(8) << 24 | wide(4) << 16 | wide(0) << 8 | 0xFF))
            }
            6 => Some(Self(value << 8 | 0xFF)),
            8 => Some(Self(value)),
            _ => None,
        }
    }

    /// 赤、緑、青。
    pub fn rgb(self) -> [u8; 3] {
        let [r, g, b, _] = self.0.to_be_bytes();
        [r, g, b]
    }

    /// 濃さを `by` 倍にする。
    pub fn faded(self, by: f32) -> Self {
        let alpha = (self.0 & 0xFF) as f32 * by.clamp(0., 1.);
        Self(self.0 & !0xFF | alpha.round() as u32)
    }

    /// 上に `over` を重ねた色。
    pub fn under(self, over: Self) -> Self {
        let alpha = (over.0 & 0xFF) as f32 / 255.;
        let (below, above) = (self.0.to_be_bytes(), over.0.to_be_bytes());
        let mix = |n: usize| {
            (f32::from(below[n]) + (f32::from(above[n]) - f32::from(below[n])) * alpha).round() as u8
        };
        Self(u32::from_be_bytes([mix(0), mix(1), mix(2), below[3]]))
    }

    /// 明るさ。黒が 0、白が 1。透けは見ない。
    pub fn luminance(self) -> f32 {
        let [r, g, b] = self.rgb().map(|c| {
            let c = f32::from(c) / 255.;
            if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// 2 色の明るさの比。同じ色なら 1、黒と白なら 21。
    pub fn contrast(self, other: Self) -> f32 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

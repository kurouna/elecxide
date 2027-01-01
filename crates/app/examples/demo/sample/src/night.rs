//! The summer triangle: three stars, and a cursor that travels between them.

pub const VEGA: Star = Star { name: "Vega", light: 0.03, color: "blue-white" };
pub const DENEB: Star = Star { name: "Deneb", light: 1.25, color: "white" };
pub const ALTAIR: Star = Star { name: "Altair", light: 0.76, color: "white" };

/// The brightest star, or none when the night is cloudy.
pub fn brightest(stars: &[Star]) -> Option<&Star> {
    stars.iter().min_by(|a, b| a.light.total_cmp(&b.light))
}

/// How many times brighter one star looks than another.
pub fn times(a: &Star, b: &Star) -> f32 {
    2.512_f32.powf(b.light - a.light)
}

pub struct Star {
    pub name: &'static str,
    /// The apparent magnitude.
    pub light: f32,
    pub color: &'static str,
}

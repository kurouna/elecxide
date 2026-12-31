//! The twelve tones between one octave and the next.

/// The pitch every other note is measured from.
const CONCERT_PITCH: f64 = 440.0;
const TONES: f64 = 12.0;

/// The frequency of the note `n` steps above concert pitch.
pub fn frequency(n: i32) -> f64 {
    CONCERT_PITCH * 2_f64.powf(f64::from(n) / 12.0)
}

/// How far apart two notes sound, in cents.
pub fn cents(low: f64, high: f64) -> f64 {
    1200.0 * (high / low).log2()
}

/// The notes of a major scale.
pub fn major(root: i32) -> [i32; 8] {
    [0, 2, 4, 5, 7, 9, 11, 12].map(|step| root + step)
}

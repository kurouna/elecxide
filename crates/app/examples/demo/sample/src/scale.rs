//! The twelve tones of an octave.

/// Every other note is tuned to this one.
const CONCERT_PITCH: f64 = 440.0;
const TONES: f64 = 12.0;

/// The note `n` steps above it, in hertz.
pub fn frequency(n: f64) -> f64 {
    CONCERT_PITCH * 2_f64.powf(n / 12.0)
}

/// How far apart two notes sound, in cents.
pub fn cents(low: f64, high: f64) -> f64 {
    1200.0 * (high / low).log2()
}

/// The notes of a major scale.
pub fn major(root: i32) -> [i32; 8] {
    let steps = [0, 2, 4, 5, 7, 9, 11, 12];
    steps.map(|step| root + step)
}

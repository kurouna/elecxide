//! 範囲を決めて作る乱数。種が同じなら同じ並びになる。

use std::fmt;

use constants::calc::RANDOM_MAX_DECIMALS;

use crate::reader::{is_digit, normalized};
use crate::whole;

const NOT_A_RANGE: &str = "give a range like 1..100";

/// 乱数を引く範囲。両端を含む。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RandomRange {
    Integer { min: i64, max: i64 },
    Decimal { min: f64, max: f64, decimals: usize },
}

impl RandomRange {
    /// `1..100`、小数を書けばその桁数の `0.0..1.0`、数だけなら 1 からその数まで。
    pub fn parse(input: &str) -> Result<Self, String> {
        let text = normalized(input);
        let text = text.trim();
        let Some((min, max)) = text.split_once("..") else {
            let max = text;
            if !is_number(max) || max.contains('.') {
                return Err(NOT_A_RANGE.into());
            }
            if value(max)? < 1. {
                return Err("a single number must be 1 or more".into());
            }
            return Self::between("1", max);
        };
        // `1...5` は、どちらの点か分からない
        if max.starts_with('.') {
            return Err(NOT_A_RANGE.into());
        }
        Self::between(min.trim_end(), max.trim_start())
    }

    fn between(low: &str, high: &str) -> Result<Self, String> {
        if !is_number(low) || !is_number(high) {
            return Err(NOT_A_RANGE.into());
        }
        let (min, max) = (value(low)?, value(high)?);
        if min > max {
            return Err("the range is empty".into());
        }
        if !low.contains('.') && !high.contains('.') {
            let whole = |v| whole(v).ok_or("the range is too large");
            return Ok(Self::Integer { min: whole(min)?, max: whole(max)? });
        }
        let decimals = |s: &str| s.split_once('.').map_or(0, |(_, fraction)| fraction.len());
        let decimals = decimals(low).max(decimals(high));
        if decimals > RANDOM_MAX_DECIMALS {
            return Err(format!("write at most {RANDOM_MAX_DECIMALS} decimal places"));
        }
        Ok(Self::Decimal { min, max, decimals })
    }

    /// `count` 個を引く。
    pub fn draw(self, count: usize, seed: u64) -> Vec<String> {
        let mut dice = Dice(seed);
        (0..count).map(|_| self.pick(dice.roll())).collect()
    }

    /// `roll` は、どの値も同じだけ出る 64 ビット。
    fn pick(self, roll: u64) -> String {
        match self {
            Self::Integer { min, max } => {
                let span = u128::from(max.abs_diff(min)) + 1;
                // 掛けて上の 64 ビットを取ると、割った余りより偏らない
                let offset = (u128::from(roll) * span) >> 64;
                (i128::from(min) + offset as i128).to_string()
            }
            Self::Decimal { min, max, decimals } => {
                // 幅を先に求めると、広い範囲で溢れる
                let ratio = (roll >> 11) as f64 / (1u64 << 53) as f64;
                let text = format!("{:.decimals$}", (min * (1. - ratio) + max * ratio).clamp(min, max));
                if text.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
                    text
                } else {
                    // `-0.0` とは書かない
                    text.trim_start_matches('-').into()
                }
            }
        }
    }
}

impl fmt::Display for RandomRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Integer { min, max } => write!(f, "{min}..{max}"),
            Self::Decimal { min, max, decimals } => write!(f, "{min:.decimals$}..{max:.decimals$}"),
        }
    }
}

fn is_number(text: &str) -> bool {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (integer, fraction) = digits.split_once('.').map_or((digits, None), |(i, f)| (i, Some(f)));
    let is_digits = |s: &str| !s.is_empty() && s.chars().all(is_digit);
    match fraction {
        Some(fraction) => is_digits(fraction) && (integer.is_empty() || is_digits(integer)),
        None => is_digits(integer),
    }
}

fn value(text: &str) -> Result<f64, String> {
    text.parse().ok().filter(|v: &f64| v.is_finite()).ok_or("the range is too large".into())
}

/// splitmix64。
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

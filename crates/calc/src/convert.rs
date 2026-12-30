//! 整数の基数を変える。

use crate::literal::{is_magnitude, prefixed};
use crate::numbers::{Rewrite, is_sign};
use crate::reader::{Reader, is_digit, is_word};
use crate::whole;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    Binary,
    Octal,
    Decimal,
    Hexadecimal,
}

impl Base {
    pub const ALL: [Self; 4] = [Self::Binary, Self::Octal, Self::Decimal, Self::Hexadecimal];

    pub fn name(self) -> &'static str {
        match self {
            Self::Binary => "binary",
            Self::Octal => "octal",
            Self::Decimal => "decimal",
            Self::Hexadecimal => "hexadecimal",
        }
    }

    pub fn write(self, value: i64) -> String {
        let (sign, size) = (if value < 0 { "-" } else { "" }, value.unsigned_abs());
        match self {
            Self::Binary => format!("{sign}0b{size:b}"),
            Self::Octal => format!("{sign}0o{size:o}"),
            Self::Decimal => format!("{sign}{size}"),
            Self::Hexadecimal => format!("{sign}0x{size:X}"),
        }
    }
}

/// 整数だけを書き直す。小数、桁区切り、位の付いた数の一部だけを変えると、別の値になるので触らない。
///
/// 大きすぎて正確に表せない整数は、`skipped` に数えて残す。
pub fn convert(text: &str, base: Base) -> Rewrite {
    let mut r = Reader::new(text);
    let mut out = Rewrite::default();
    while let Some(c) = r.peek() {
        let (start, mut ahead) = (r.at, r);
        let sign = if is_sign(&r) { ahead.bump().map_or(1., |_| -1.) } else { 1. };
        if !ahead.peek().is_some_and(is_word) {
            r.bump();
            continue;
        }
        let is_free = starts_free(&r);
        let value = if is_free { integer(&mut ahead) } else { None };
        match value {
            Some(value) if ends_free(&ahead) => {
                r = ahead;
                match whole(sign * value) {
                    Some(value) => out.set(text, start..r.at, base.write(value)),
                    None => out.skipped += 1,
                }
            }
            _ if is_word(c) => _ = r.skip(is_word),
            _ => _ = r.bump(),
        }
    }
    out
}

fn integer(r: &mut Reader<'_>) -> Option<f64> {
    prefixed(r).map(|l| l.to_f64()).or_else(|| {
        let start = r.at;
        (r.skip(is_digit) > 0).then(|| r.since(start).parse().ok())?
    })
}

/// 前の数の続きではない。
fn starts_free(r: &Reader<'_>) -> bool {
    let mut before = r.before();
    match before.next() {
        Some('.') => false,
        Some(',') => !before.next().is_some_and(is_digit),
        Some(c) => !is_word(c),
        None => true,
    }
}

/// 後ろに数の続きが無い。
fn ends_free(r: &Reader<'_>) -> bool {
    let mut ahead = *r;
    match ahead.bump() {
        Some('.') => false,
        Some(',') => !ahead.peek().is_some_and(is_digit),
        Some(c) => !is_word(c) && !is_magnitude(c),
        None => true,
    }
}

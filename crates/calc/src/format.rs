//! 数の見せ方。

use crate::{MAX_SAFE, whole};

/// 答えに見せる桁の数。これより下には、2 進の小数の誤差が見える。
const DIGITS: usize = 12;
/// 割合に見せる桁の数。
const PERCENT_DIGITS: usize = 4;

/// 有効数字 `digits` 桁に丸める。ちょうど半分なら 0 から遠い方へ。
fn significant(value: f64, digits: usize) -> f64 {
    const REST: &str = "50000000000000000000";
    let size = value.abs();
    let long = format!("{size:.*e}", digits - 1 + REST.len());
    let is_half = long.split_once('e').is_some_and(|(mantissa, _)| mantissa.ends_with(REST));
    // 書式は半分を偶数へ寄せるので、ほんの少し大きくしておく
    let size = if is_half { size.next_up() } else { size };
    format!("{size:.*e}", digits - 1).parse().unwrap_or(size).copysign(value)
}

/// 見せるために丸めた値。丸められていない整数に、誤差は無い。丸めると、本文に違う数を書いてしまう。
fn rounded(value: f64) -> f64 {
    if whole(value).is_some() { value } else { significant(value, DIGITS) }
}

/// 元の数に戻せる、いちばん短い書き方。とても大きい数と小さい数は指数で書く。
pub fn plain(value: f64) -> String {
    let size = value.abs();
    if value == 0. {
        "0".into()
    } else if value.is_infinite() {
        if value > 0. { "Infinity".into() } else { "-Infinity".into() }
    } else if size >= 1e21 {
        format!("{value:e}").replace('e', "e+")
    } else if size < 1e-6 {
        format!("{value:e}")
    } else {
        value.to_string()
    }
}

/// 本文に入れる、答えの書き方。
pub fn number(value: f64) -> String {
    if value.is_finite() { plain(rounded(value)) } else { plain(value) }
}

/// エコー行で読むための、3 桁ごとに区切った書き方。
pub fn grouped(value: f64) -> String {
    let text = number(value);
    if text.contains('e') || !value.is_finite() {
        return text;
    }
    let (integer, fraction) = text.split_once('.').map_or((&*text, None), |(i, f)| (i, Some(f)));
    let (sign, digits) = integer.strip_prefix('-').map_or(("", integer), |digits| ("-", digits));
    let mut out = sign.to_owned();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    if let Some(fraction) = fraction {
        out.push('.');
        out.push_str(fraction);
    }
    out
}

/// `1 number`、`1,234 numbers`。
pub fn counted(count: usize, what: &str) -> String {
    format!("{} {what}{}", grouped(count as f64), if count == 1 { "" } else { "s" })
}

/// 比を百分率で。
pub fn percent(ratio: f64) -> String {
    format!("{}%", number(significant(ratio * 100., PERCENT_DIGITS)))
}

/// 答えに、整数なら 16 進と 2 進を添える。
pub fn describe(value: f64) -> String {
    let text = number(value);
    let rounded = rounded(value);
    let size = rounded.abs();
    if rounded.fract() != 0. || !(10. ..=MAX_SAFE).contains(&size) {
        return text;
    }
    let (sign, size) = (if rounded < 0. { "-" } else { "" }, size as u64);
    // 32 桁を超える 2 進は、読めない
    let binary = u32::try_from(size).map_or(String::new(), |size| format!(", {sign}0b{size:b}"));
    format!("{text} ({sign}0x{size:X}{binary})")
}

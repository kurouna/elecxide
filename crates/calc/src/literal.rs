//! 1 つの数の書き方。桁区切り、小数、指数、位の漢字、基数の接頭辞。

use crate::reader::{Reader, is_digit};

/// 小さい位と、その後ろにも付く大きい位。値は、続く 0 の数。
const SMALL: &[(char, u32)] = &[('十', 1), ('百', 2), ('千', 3)];
const LARGE: &[(char, u32)] = &[('万', 4), ('億', 8), ('兆', 12)];

pub(crate) fn is_magnitude(c: char) -> bool {
    SMALL.iter().chain(LARGE).any(|(m, _)| *m == c)
}

/// 書かれたままの、符号の無い数。倍精度に丸めるか、正確に読むかは、使う側が決める。
#[derive(Clone, Debug)]
pub(crate) enum Literal {
    /// `mantissa` は桁と小数点だけ。`exponent` は無ければ空。`zeros` は位の漢字の分。
    Decimal {
        mantissa: String,
        exponent: String,
        zeros: u32,
    },
    Based {
        radix: u32,
        digits: String,
    },
}

impl Literal {
    pub fn to_f64(&self) -> f64 {
        match self {
            Self::Decimal { mantissa, exponent, zeros } => {
                let exponent = if exponent.is_empty() { "0" } else { exponent };
                let value: f64 = format!("{mantissa}e{exponent}").parse().unwrap_or(f64::NAN);
                value * 10u64.pow(*zeros) as f64
            }
            Self::Based { radix, digits } => digits
                .chars()
                .filter_map(|c| c.to_digit(*radix))
                .fold(0., |value, digit| value * f64::from(*radix) + f64::from(digit)),
        }
    }
}

/// `0xFF` か、`1,234.5e3万`。`trailing_point` なら `1.` も受ける。
pub(crate) fn literal(r: &mut Reader<'_>, grouping: bool, trailing_point: bool) -> Option<Literal> {
    prefixed(r).or_else(|| decimal(r, grouping, trailing_point))
}

/// 整数の部分。`grouping` なら 3 桁ごとの区切りも読む。
fn integer(r: &mut Reader<'_>, grouping: bool) -> bool {
    let digits = r.skip(is_digit);
    if grouping && (1..=3).contains(&digits) {
        while group(r) {}
    }
    digits > 0
}

/// 区切りの後ろがちょうど 3 桁のときだけ読む。`1,2345` は区切りではない。
fn group(r: &mut Reader<'_>) -> bool {
    let mut ahead = *r;
    let is_group = ahead.eat(|c| c == ',').is_some() && ahead.skip(is_digit) == 3;
    if is_group {
        *r = ahead;
    }
    is_group
}

/// 小数点とその後ろの桁。
fn fraction(r: &mut Reader<'_>) -> bool {
    let mut ahead = *r;
    let is_fraction = ahead.eat(|c| c == '.').is_some() && ahead.skip(is_digit) > 0;
    if is_fraction {
        *r = ahead;
    }
    is_fraction
}

fn exponent(r: &mut Reader<'_>) -> String {
    let mut ahead = *r;
    if ahead.eat(|c| matches!(c, 'e' | 'E')).is_some() {
        let start = ahead.at;
        ahead.eat(|c| matches!(c, '+' | '-'));
        if ahead.skip(is_digit) > 0 {
            *r = ahead;
            return ahead.since(start);
        }
    }
    String::new()
}

/// `3百万` の「百万」。
fn magnitude(r: &mut Reader<'_>) -> u32 {
    let mut unit = |units: &[(char, u32)]| {
        let c = r.eat(|c| units.iter().any(|(u, _)| *u == c))?;
        units.iter().find(|(u, _)| *u == c).map(|(_, zeros)| *zeros)
    };
    unit(SMALL).unwrap_or(0) + unit(LARGE).unwrap_or(0)
}

fn decimal(r: &mut Reader<'_>, grouping: bool, trailing_point: bool) -> Option<Literal> {
    let start = r.at;
    let has_integer = integer(r, grouping);
    let has_fraction = fraction(r);
    if !has_integer && !has_fraction {
        return None;
    }
    let mantissa = r.since(start).replace(',', "");
    if trailing_point && !has_fraction {
        r.eat(|c| c == '.');
    }
    Some(Literal::Decimal { mantissa, exponent: exponent(r), zeros: magnitude(r) })
}

/// 分数の分母。`2` や `3万`。
pub(crate) fn denominator(r: &mut Reader<'_>) -> Option<Literal> {
    let start = r.at;
    let mantissa = integer(r, false).then(|| r.since(start))?;
    Some(Literal::Decimal { mantissa, exponent: String::new(), zeros: magnitude(r) })
}

/// `0xFF`、`0b1010`、`0o17`。
pub(crate) fn prefixed(r: &mut Reader<'_>) -> Option<Literal> {
    let mut ahead = *r;
    ahead.eat(|c| c == '0')?;
    let radix = match ahead.bump()?.to_ascii_lowercase() {
        'x' => 16,
        'b' => 2,
        'o' => 8,
        _ => return None,
    };
    let start = ahead.at;
    if ahead.skip(|c| c.is_digit(radix)) == 0 {
        return None;
    }
    *r = ahead;
    Some(Literal::Based { radix, digits: ahead.since(start) })
}

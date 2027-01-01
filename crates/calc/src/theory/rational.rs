//! 正確な分数。小数も分数として読み、丸めずに足す。

use std::fmt;

use constants::calc::{EXACT_MAX_DIGITS, EXACT_SUM_MAX_BITS};

use super::natural::Natural;
use crate::literal::{Literal, denominator, literal};
use crate::numbers::is_sign;
use crate::reader::{Reader, is_digit, is_word};

/// 約分した分数。分母は 0 にならない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rational {
    is_negative: bool,
    numerator: Natural,
    denominator: Natural,
}

impl Rational {
    /// 分母が 0 なら `None`。
    pub fn new(is_negative: bool, numerator: Natural, denominator: Natural) -> Option<Self> {
        let gcd = if denominator.is_one() { denominator.clone() } else { numerator.gcd(&denominator) };
        let reduce = |n: Natural| if gcd.is_one() { Some(n) } else { n.divided(&gcd).map(|(n, _)| n) };
        (!denominator.is_zero()).then_some(())?;
        let is_negative = is_negative && !numerator.is_zero();
        Some(Self { is_negative, numerator: reduce(numerator)?, denominator: reduce(denominator)? })
    }

    fn zero() -> Self {
        Self { is_negative: false, numerator: Natural::default(), denominator: Natural::from(1) }
    }

    fn plus(&self, other: &Self) -> Self {
        let (a, b, denominator) = if self.denominator == other.denominator {
            (self.numerator.clone(), other.numerator.clone(), self.denominator.clone())
        } else {
            (
                self.numerator.times(&other.denominator),
                other.numerator.times(&self.denominator),
                self.denominator.times(&other.denominator),
            )
        };
        let (is_negative, numerator) = if self.is_negative == other.is_negative {
            (self.is_negative, a.plus(&b))
        } else {
            (if a < b { other.is_negative } else { self.is_negative }, a.difference(&b))
        };
        Self::new(is_negative, numerator, denominator).unwrap_or_else(Self::zero)
    }

    /// 正確な和。
    ///
    /// 分母に共通の約数が無いと、足すたびに桁が増えて終わらなくなるので、長くなりすぎたら断る。
    pub fn sum(values: &[Self]) -> Result<Self, String> {
        // 分母の同じものを先に足せば、大きな分母の約分は、分母の種類の数だけで済む
        let mut values: Vec<_> = values.iter().collect();
        values.sort_by(|a, b| a.denominator.cmp(&b.denominator));
        Self::sum_in_order(&values)
    }

    /// 半分ずつ足す。前から順に足すと、大きくなった分母を何度も約分することになる。
    fn sum_in_order(values: &[&Self]) -> Result<Self, String> {
        let sum = match values {
            [] => Self::zero(),
            [one] => (*one).clone(),
            _ => {
                let (a, b) = values.split_at(values.len() / 2);
                Self::sum_in_order(a)?.plus(&Self::sum_in_order(b)?)
            }
        };
        let is_short = sum.numerator.bits().max(sum.denominator.bits()) <= EXACT_SUM_MAX_BITS;
        is_short.then_some(sum).ok_or("the exact sum is too long".into())
    }

    pub fn is_whole(&self) -> bool {
        self.denominator.is_one()
    }

    /// いちばん近い倍精度。
    pub fn to_f64(&self) -> f64 {
        let size = self.numerator.ratio(&self.denominator).unwrap_or(f64::NAN);
        if self.is_negative { -size } else { size }
    }
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.is_negative { "-" } else { "" };
        write!(f, "{sign}{}", self.numerator)?;
        if self.is_whole() { Ok(()) } else { write!(f, "/{}", self.denominator) }
    }
}

/// 文章の中の分数、小数、整数。日付のような `2026/09/06` や `1.2.3` は、数の一部だけを拾わず飛ばす。
///
/// 桁の多すぎる数があれば断る。
pub fn rationals(text: &str) -> Result<Vec<Rational>, String> {
    let mut r = Reader::new(text);
    let mut found = Vec::new();
    while r.peek().is_some() {
        let is_free = !r.before().next().is_some_and(|c| is_word(c) || matches!(c, '.' | '/'));
        let mut ahead = r;
        let is_negative = is_sign(&r);
        ahead.eat(|c| c == '+' || (is_negative && c == '-'));
        if let Some((numerator, denominator)) = is_free.then(|| parts(&mut ahead)).flatten() {
            found.extend(value(is_negative, &numerator, denominator.as_ref())?);
        } else if ahead.at == r.at {
            ahead.bump();
        }
        // 数でなかったものの途中から読み直しても、同じ所で終わるので、やはり数ではない
        r = ahead;
    }
    Ok(found)
}

/// 1 つの数か、分数の分子と分母。後ろに数の続きがあれば `None` で、読んだ所までは進む。
fn parts(r: &mut Reader<'_>) -> Option<(Literal, Option<Literal>)> {
    let numerator = literal(r, true, false)?;
    let mut ahead = *r;
    let is_decimal = matches!(numerator, Literal::Decimal { .. });
    let below = (is_decimal && ahead.eat(|c| c == '/').is_some()).then(|| denominator(&mut ahead)).flatten();
    if below.is_some() {
        *r = ahead;
    }
    let mut ahead = *r;
    let is_whole = match ahead.bump() {
        // 文の終わりの点は、数の続きではない。`1..6` は、片方の端だけを拾わない
        Some('.') => !ahead.peek().is_some_and(|c| is_word(c) || c == '.'),
        Some('/') => !ahead.peek().is_some_and(is_digit),
        Some(c) => !is_word(c),
        None => true,
    };
    is_whole.then_some((numerator, below))
}

/// `1.5/2` のような小数の比と、分母が 0 のものは数えない。
fn value(is_negative: bool, above: &Literal, below: Option<&Literal>) -> Result<Option<Rational>, String> {
    let read = |literal| exact(literal).ok_or("a number is too long to add exactly");
    let (n, d) = match below {
        None => read(above)?,
        Some(_) if !is_integer(above) => return Ok(None),
        Some(below) => (read(above)?.0, read(below)?.0),
    };
    Ok(Rational::new(is_negative, n, d))
}

/// 小数点も指数も無い。
fn is_integer(literal: &Literal) -> bool {
    matches!(literal, Literal::Decimal { mantissa, exponent, .. } if exponent.is_empty() && !mantissa.contains('.'))
}

/// 丸めない値を、分子と分母で。長すぎれば、大きな数を作る前に `None`。
fn exact(literal: &Literal) -> Option<(Natural, Natural)> {
    let fits = |digits: usize| (digits <= EXACT_MAX_DIGITS).then_some(digits);
    match literal {
        Literal::Based { radix, digits } => {
            fits(digits.len())?;
            Some((Natural::from_digits(digits, *radix)?, Natural::from(1)))
        }
        Literal::Decimal { mantissa, exponent, zeros } => {
            let exponent: i32 = if exponent.is_empty() { 0 } else { exponent.parse().ok()? };
            let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
            // 10 の何乗を掛けるか。負なら分母へ回す
            let shift = i64::from(exponent) + i64::from(*zeros) - i64::try_from(fraction.len()).ok()?;
            let size = fits(usize::try_from(shift.unsigned_abs()).ok()?)?;
            let digits = format!("{whole}{fraction}");
            let (up, down) = if shift < 0 { (0, size) } else { (size, 0) };
            fits(digits.len() + up)?;
            Some((Natural::parse(&digits)?.times(&Natural::power_of_ten(up)), Natural::power_of_ten(down)))
        }
    }
}

//! 連分数と、小数に近い分数。

use constants::calc::{CONTINUED_TERMS, FRACTION_MAX_DENOMINATOR};

use crate::format::plain;

/// 残りがこれより小さければ、割り切れたと見なす。
const EPSILON: f64 = 1e-12;

/// 正則連分数に開いたもの。
#[derive(Clone, Debug, PartialEq)]
pub struct ContinuedFraction {
    pub terms: Vec<f64>,
    /// 途中で打ち切った分数。分子と分母。後のものほど近い。
    pub convergents: Vec<(f64, f64)>,
    /// 割り切れて終わったか。
    pub is_exact: bool,
}

impl ContinuedFraction {
    pub fn of(value: f64) -> Self {
        Self::expand(value, CONTINUED_TERMS)
    }

    pub(super) fn expand(value: f64, max_terms: usize) -> Self {
        let mut out = Self { terms: Vec::new(), convergents: Vec::new(), is_exact: false };
        let mut x = value;
        let (mut before, mut last) = ((0., 1.), (1., 0.));
        while out.terms.len() < max_terms && x.is_finite() {
            let term = x.floor();
            (before, last) = (last, (term * last.0 + before.0, term * last.1 + before.1));
            out.terms.push(term);
            out.convergents.push(last);
            let rest = x - term;
            out.is_exact = rest < EPSILON;
            if out.is_exact {
                break;
            }
            x = 1. / rest;
        }
        out
    }
}

impl std::fmt::Display for ContinuedFraction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut terms: Vec<_> = self.terms.iter().map(|t| plain(*t)).collect();
        if !self.is_exact {
            terms.push("…".into());
        }
        write!(f, "[{}]", terms.join(", ").replacen(", ", "; ", 1))
    }
}

/// 小数に近い分数の、分子と分母。整数の分母は 1。
pub fn to_fraction(value: f64) -> Option<(f64, f64)> {
    if !value.is_finite() {
        return None;
    }
    let mut x = value.abs();
    let (mut before, mut last) = ((1., 0.), (x.floor(), 1.));
    while x.fract() != 0. {
        x = 1. / x.fract();
        let next = (x.floor() * last.0 + before.0, x.floor() * last.1 + before.1);
        if next.1 > FRACTION_MAX_DENOMINATOR || !next.0.is_finite() {
            break;
        }
        (before, last) = (last, next);
    }
    Some((last.0.copysign(value), last.1))
}

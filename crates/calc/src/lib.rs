//! 電卓。式を計算し、文章の中の数を読み、書き換える。
//!
//! 本文を書き換えるものは、変える所だけを `Edits` で返す。エディタもカーソルも知らない。
//! 位置はどれも、渡された文字列の中のバイト。

mod convert;
mod expression;
mod finance;
mod format;
mod literal;
mod manuscript;
mod numbers;
mod random;
mod reader;
mod rewrite;
mod sequence;
mod statistics;
mod theory;

use std::ops::Range;

pub use convert::{Base, convert};
pub use expression::{Extracted, evaluate, extract_at};
pub use finance::{Drawdown, Loan, Returns, loan, max_drawdown, returns, volatility};
pub use format::{counted, describe, grouped, number, percent, plain};
pub use manuscript::{Manuscript, manuscript};
pub use numbers::{Number, Rewrite, numbers, recompute, rewrite};
pub use random::RandomRange;
pub use rewrite::{
    Column, cumulative, differences, percentages, residues, rounded, scaled, square_meters, tax_excluded,
    tax_included, tsubo, withholding, z_scores,
};
pub use sequence::{Pattern, Sequence, sequence};
pub use statistics::{Metric, Statistics};
pub use theory::continued::{ContinuedFraction, to_fraction};
pub use theory::identify::identify;
pub use theory::integers::{Bezout, Factors, Perfection, bezout, binomial, factorize, gcd, inverse, lcm};
pub use theory::natural::Natural;
pub use theory::rational::{Rational, rationals};
pub use theory::report::number_theory;

/// 前から順で、重ならない置き換え。
pub type Edits = Vec<(Range<usize>, String)>;

/// 途中の値が倍精度を超えて、答えを出せないとき。
const TOO_LARGE: &str = "the numbers are too large";

/// 答えに使える値だけを通す。溢れた値は、次の計算でもっともらしい数に化けることがある。
fn finite(value: f64) -> Result<f64, String> {
    if value.is_finite() { Ok(value) } else { Err(TOO_LARGE.into()) }
}

/// 倍精度で 1 つずつ数えられる整数の上限 (2^53 - 1)。
const MAX_SAFE: f64 = 9_007_199_254_740_991.;

/// 丸められていない整数なら、その値。
fn whole(value: f64) -> Option<i64> {
    (value.fract() == 0. && value.abs() <= MAX_SAFE).then_some(value as i64)
}

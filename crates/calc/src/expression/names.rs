//! 式の中で使える定数と関数。

use std::f64::consts::{E, GOLDEN_RATIO, PI, TAU};

use crate::format::plain;
use crate::rewrite::{SQUARE_METERS_PER_TSUBO, round_half_up, round_to};
use crate::theory::integers::{gcd2, lcm2};
use crate::whole;

/// 170 の階乗を超えると、倍精度では表せない。
const MAX_FACTORIAL: f64 = 170.;
const MAX_ROUND_DIGITS: f64 = 15.;

pub(super) fn constant(name: &str) -> Option<f64> {
    Some(match name {
        "pi" => PI,
        "e" => E,
        "tau" => TAU,
        "phi" => GOLDEN_RATIO,
        "percent" => 0.01,
        "permille" => 0.001,
        "bp" => 0.0001,
        "k" | "thousand" | "kb" => 1e3,
        "million" | "mb" => 1e6,
        "billion" | "gb" => 1e9,
        "trillion" | "tb" | "cho" => 1e12,
        "man" => 1e4,
        "oku" => 1e8,
        "kib" => 1024.,
        "mib" => 1_048_576.,
        "gib" => 1_073_741_824.,
        "tib" => 1_099_511_627_776.,
        "minute" => 60.,
        "hour" => 3600.,
        "day" => 86_400.,
        "week" => 604_800.,
        "tsubo" => SQUARE_METERS_PER_TSUBO,
        _ => return None,
    })
}

type Outcome = Result<f64, String>;

/// 関数。受ける引数の数ごとに分ける。
#[derive(Clone, Copy)]
pub(super) enum Function {
    One(fn(f64) -> f64),
    TryOne(fn(f64) -> Outcome),
    Two(fn(f64, f64) -> f64),
    OneOrTwo(fn(f64, Option<f64>) -> Outcome),
    Many(fn(&[f64]) -> f64),
    /// 整数だけを受けて、前から順に畳む。
    Integers(fn(f64, f64) -> f64, f64),
    /// 32 ビットの整数の演算。
    Bits(fn(i32, i32) -> i32),
}

use Function::{Bits, Integers, Many, One, OneOrTwo, TryOne, Two};

const FUNCTIONS: &[(&str, Function)] = &[
    ("sqrt", One(f64::sqrt)),
    ("cbrt", One(f64::cbrt)),
    ("abs", One(f64::abs)),
    ("exp", One(f64::exp)),
    ("sign", One(|x| if x == 0. { 0. } else { x.signum() })),
    ("pow", Two(f64::powf)),
    ("ln", One(f64::ln)),
    ("log", OneOrTwo(|x, base| Ok(base.map_or_else(|| x.log10(), |base| x.ln() / base.ln())))),
    ("log2", One(f64::log2)),
    ("log10", One(f64::log10)),
    ("sin", One(f64::sin)),
    ("cos", One(f64::cos)),
    ("tan", One(f64::tan)),
    ("asin", One(f64::asin)),
    ("acos", One(f64::acos)),
    ("atan", One(f64::atan)),
    ("atan2", Two(f64::atan2)),
    ("sinh", One(f64::sinh)),
    ("cosh", One(f64::cosh)),
    ("tanh", One(f64::tanh)),
    ("rad", One(|degrees| degrees * PI / 180.)),
    ("deg", One(|radians| radians * 180. / PI)),
    ("floor", One(f64::floor)),
    ("ceil", One(f64::ceil)),
    ("trunc", One(f64::trunc)),
    ("round", OneOrTwo(round)),
    ("min", Many(|xs| extreme(xs, f64::min))),
    ("max", Many(|xs| extreme(xs, f64::max))),
    ("hypot", Many(|xs| xs.iter().copied().fold(0., f64::hypot))),
    ("avg", Many(|xs| xs.iter().sum::<f64>() / xs.len() as f64)),
    ("sum", Many(|xs| xs.iter().sum())),
    ("fact", TryOne(factorial)),
    ("gcd", Integers(gcd2, 0.)),
    ("lcm", Integers(lcm2, 1.)),
    ("and", Bits(|a, b| a & b)),
    ("or", Bits(|a, b| a | b)),
    ("xor", Bits(|a, b| a ^ b)),
    ("not", TryOne(|x| Ok(f64::from(!int32(x, "not")?)))),
    ("shl", Bits(shift_left)),
    ("shr", Bits(shift_right)),
];

pub(super) fn function(name: &str) -> Option<Function> {
    FUNCTIONS.iter().find(|(n, _)| *n == name).map(|(_, f)| *f)
}

impl Function {
    pub fn call(self, name: &str, args: &[f64]) -> Outcome {
        match (self, args) {
            (One(f), &[x]) => Ok(f(x)),
            (TryOne(f), &[x]) => f(x),
            (Two(f), &[a, b]) => Ok(f(a, b)),
            (OneOrTwo(f), &[x]) => f(x, None),
            (OneOrTwo(f), &[x, y]) => f(x, Some(y)),
            (Bits(f), &[a, b]) => Ok(f64::from(f(int32(a, name)?, int32(b, name)?))),
            (Many(f), [_, ..]) => Ok(f(args)),
            (Integers(f, first), [_, ..]) if args.iter().all(|x| whole(*x).is_some()) => {
                Ok(args.iter().copied().fold(first, f))
            }
            (Integers(..), [_, ..]) => Err(format!("{name} needs whole numbers")),
            (Many(_) | Integers(..), []) => Err(format!("{name} needs at least one argument")),
            (OneOrTwo(_), _) => Err(format!("{name} takes 1-2 arguments, got {}", args.len())),
            (One(_) | TryOne(_), _) => Err(format!("{name} takes 1 argument(s), got {}", args.len())),
            (Two(_) | Bits(_), _) => Err(format!("{name} takes 2 argument(s), got {}", args.len())),
        }
    }
}

/// 数でないものが混ざれば、答えも数でない。
fn extreme(xs: &[f64], pick: fn(f64, f64) -> f64) -> f64 {
    let mixed = |a: f64, b: f64| if a.is_nan() || b.is_nan() { f64::NAN } else { pick(a, b) };
    xs.iter().copied().reduce(mixed).unwrap_or(f64::NAN)
}

fn round(x: f64, digits: Option<f64>) -> Outcome {
    match digits {
        None => Ok(round_half_up(x)),
        Some(d) if d.fract() == 0. && d.abs() <= MAX_ROUND_DIGITS => Ok(round_to(x, d as i32)),
        Some(_) => Err(format!("round needs 0-{} digits", plain(MAX_ROUND_DIGITS))),
    }
}

pub(super) fn factorial(n: f64) -> Outcome {
    if n.fract() != 0. || !(0. ..=f64::MAX).contains(&n) {
        return Err("Factorial needs a non-negative integer".into());
    }
    if n > MAX_FACTORIAL {
        return Err("Factorial is too large".into());
    }
    Ok((2..=n as u32).map(f64::from).product())
}

pub(super) fn int32(value: f64, what: &str) -> Result<i32, String> {
    let value = whole(value).and_then(|v| i32::try_from(v).ok());
    value.ok_or_else(|| format!("{what} needs 32-bit integers"))
}

/// 動かす量は、C や JavaScript と同じく下の 5 ビットだけを見る。
pub(super) fn shift_left(value: i32, by: i32) -> i32 {
    value.wrapping_shl(by as u32)
}

pub(super) fn shift_right(value: i32, by: i32) -> i32 {
    value.wrapping_shr(by as u32)
}

//! 並んだ数を、同じ長さの別の並びに直す。

use crate::statistics::Statistics;
use crate::theory::integers::NOT_A_MODULUS;
use crate::{finite, whole};

const NO_NUMBERS: &str = "no numbers to transform";

/// 書き直した値。`None` は、その数には当てられないもの。
pub type Column = Result<Vec<Option<f64>>, String>;

fn each(values: &[f64], f: impl Fn(f64) -> f64) -> Column {
    Ok(values.iter().map(|v| Some(f(*v))).collect())
}

/// 全体に占める割合 (%)。
pub fn percentages(values: &[f64]) -> Column {
    let stats = Statistics::of(values).ok_or(NO_NUMBERS)?;
    let sum = finite(stats.sum)?;
    if sum == 0. {
        return Err("the numbers add up to zero, so there is no share to compute".into());
    }
    each(values, |v| v / sum * 100.)
}

/// 前の数との差。列の長さを変えないよう、最初は 0 にする。
pub fn differences(values: &[f64]) -> Column {
    if values.len() < 2 {
        return Err("at least two numbers are needed for differences".into());
    }
    let steps = values.windows(2).map(|w| Some(w[1] - w[0]));
    Ok(std::iter::once(Some(0.)).chain(steps).collect())
}

/// そこまでの合計。溢れたら、その後の合計もすべて正しくないので断る。
pub fn cumulative(values: &[f64]) -> Column {
    let mut sum = 0.;
    let sums = values.iter().map(|v| {
        sum += v;
        finite(sum).map(Some)
    });
    if values.is_empty() { Err(NO_NUMBERS.into()) } else { sums.collect() }
}

/// 平均を 0、標準偏差を 1 にそろえた値。
pub fn z_scores(values: &[f64]) -> Column {
    let stats = Statistics::of(values).ok_or(NO_NUMBERS)?;
    let spread = finite(stats.stdev)?;
    if spread == 0. {
        return Err("every number is the same, so there is no spread to divide by".into());
    }
    each(values, |v| (v - stats.mean) / spread)
}

/// 四捨五入。負の数の半分は 0 の方へ寄る。
pub(crate) fn round_half_up(value: f64) -> f64 {
    let floor = value.floor();
    if value - floor >= 0.5 { floor + 1. } else { floor }
}

/// 小数点の後ろの `digits` 桁に丸める。負なら 10 の位、100 の位と上がる。
pub(crate) fn round_to(value: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    let scaled = value * scale;
    // 溢れるほど大きければ、丸める桁はもう無い
    if scaled.is_finite() { round_half_up(scaled) / scale } else { value }
}

pub fn rounded(values: &[f64], digits: i64) -> Column {
    match i32::try_from(digits) {
        Ok(digits @ 0..=15) => each(values, |v| round_to(v, digits)),
        _ => Err("digits must be between 0 and 15".into()),
    }
}

/// `modulus` で割った 0 以上の余り。整数でない数と、大きすぎて正確に表せない整数には当てられない。
pub fn residues(values: &[f64], modulus: f64) -> Column {
    let modulus = whole(modulus).filter(|m| *m >= 2).ok_or(NOT_A_MODULUS)?;
    Ok(values.iter().map(|v| whole(*v).map(|v| v.rem_euclid(modulus) as f64)).collect())
}

pub fn scaled(values: &[f64], factor: f64) -> Column {
    each(values, |v| v * factor)
}

/// 1 坪の平方メートル。1 間は 20/11 メートル。
pub(crate) const SQUARE_METERS_PER_TSUBO: f64 = 400. / 121.;

pub fn tsubo(values: &[f64]) -> Column {
    each(values, |v| v / SQUARE_METERS_PER_TSUBO)
}

pub fn square_meters(values: &[f64]) -> Column {
    each(values, |v| v * SQUARE_METERS_PER_TSUBO)
}

fn check_tax(percent: f64) -> Result<(), String> {
    let is_rate = (0. ..100.).contains(&percent);
    if is_rate { Ok(()) } else { Err("the tax rate must be between 0 and 100".into()) }
}

/// 端数を切り捨てる。倍精度の誤差で整数のすぐ隣に落ちた値は、その整数と見なす。
fn without_fraction(value: f64) -> f64 {
    let nearest = value.round();
    // 額が大きいと誤差の幅も広がるが、本物の端数 (百分の 1 ほど) までは呑み込まない
    let noise = (value.abs() * 4. * f64::EPSILON).min(1e-3);
    if (value - nearest).abs() <= noise { nearest } else { value.floor() }
}

/// 税込みの額。端数は切り捨てる。
pub fn tax_included(values: &[f64], percent: f64) -> Column {
    check_tax(percent)?;
    each(values, |v| without_fraction(v * (100. + percent) / 100.))
}

/// 税抜きの額。端数は切り捨てる。
pub fn tax_excluded(values: &[f64], percent: f64) -> Column {
    check_tax(percent)?;
    each(values, |v| without_fraction(v * 100. / (100. + percent)))
}

/// 源泉徴収の税率が上がる額と、その前と後の率。復興特別所得税を含む。
const WITHHOLDING_STEP: f64 = 1_000_000.;
const WITHHOLDING_RATE: f64 = 0.1021;
const WITHHOLDING_HIGH_RATE: f64 = 0.2042;

/// 報酬に掛かる源泉徴収の税額。
pub fn withholding(values: &[f64]) -> Column {
    each(values, |fee| {
        let (low, high) = (fee.clamp(0., WITHHOLDING_STEP), (fee - WITHHOLDING_STEP).max(0.));
        without_fraction(low * WITHHOLDING_RATE + high * WITHHOLDING_HIGH_RATE)
    })
}

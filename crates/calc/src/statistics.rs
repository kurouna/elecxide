//! 並んだ数のまとめ。

use std::collections::HashMap;

use crate::TOO_LARGE;
use crate::format::{counted, grouped, number};

/// 2 乗しても桁を失わない大きさの下限。上限は、その逆数。
const LEAST_SQUARABLE: f64 = 1e-100;

/// 値の並びのまとめ。
#[derive(Clone, Debug, PartialEq)]
pub struct Statistics {
    pub count: usize,
    pub sum: f64,
    pub mean: f64,
    pub median: f64,
    pub min: f64,
    pub max: f64,
    /// 標本のばらつき。1 個だけなら 0。
    pub variance: f64,
    pub stdev: f64,
    pub population_variance: f64,
    pub population_stdev: f64,
    pub q1: f64,
    pub q3: f64,
    pub product: f64,
    /// いちばん多く出た値。どれも 1 回ずつなら無い。
    pub mode: Option<f64>,
}

impl Statistics {
    /// 数が無ければ `None`。
    pub fn of(values: &[f64]) -> Option<Self> {
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        let (min, max) = (*sorted.first()?, *sorted.last()?);
        let count = values.len();
        let sum: f64 = values.iter().sum();
        // 和が溢れても、平均は値の間にある
        let mean =
            if sum.is_finite() { sum / count as f64 } else { values.iter().map(|v| v / count as f64).sum() };
        // 2 乗の和から平均の 2 乗を引くと桁落ちするので、差を取ってから 2 乗する
        let gaps = values.iter().map(|v| v - mean);
        // 小さい差や大きい差の 2 乗は 0 や無限大になるので、いちばん大きい差を 1 と見て足す
        let largest = gaps.clone().fold(0., |max: f64, gap| max.max(gap.abs()));
        let unit = if (LEAST_SQUARABLE..=1. / LEAST_SQUARABLE).contains(&largest) || largest == 0. {
            1.
        } else {
            largest
        };
        let squares: f64 = gaps.map(|gap| (gap / unit).powi(2)).sum();
        let of = |count: usize| {
            let variance = squares / count as f64;
            (variance * unit * unit, variance.sqrt() * unit)
        };
        let (population_variance, population_stdev) = of(count);
        let (variance, stdev) = if count > 1 { of(count - 1) } else { (0., 0.) };
        Some(Self {
            count,
            sum,
            mean,
            median: quantile(&sorted, 0.5),
            min,
            max,
            variance,
            stdev,
            population_variance,
            population_stdev,
            q1: quantile(&sorted, 0.25),
            q3: quantile(&sorted, 0.75),
            product: values.iter().product(),
            mode: mode(values),
        })
    }

    /// エコー行に出す 1 行。
    pub fn summary(&self) -> String {
        let count = counted(self.count, "number");
        let sum = if self.sum.is_finite() { grouped(self.sum) } else { "too large".into() };
        format!("Sum: {sum} ({count}, mean {})", grouped(self.mean))
    }

    /// 1 行に 1 つずつの一覧。値は、そのまま計算に使えるよう区切らない。
    pub fn report(&self) -> String {
        let rows = Metric::ALL.iter().filter_map(|m| Some((m.row()?, m.of(self).ok())));
        let width = Metric::ALL.iter().filter_map(|m| m.row()).map(str::len).max().unwrap_or(0);
        rows.map(|(name, value)| format!("{name:width$}  {}\n", value.map_or("-".into(), number))).collect()
    }
}

/// 表計算の `PERCENTILE.INC` と同じく、間は直線で補う。
fn quantile(sorted: &[f64], at: f64) -> f64 {
    let place = (sorted.len() - 1) as f64 * at;
    let (lower, upper) = (sorted[place.floor() as usize], sorted[place.ceil() as usize]);
    let step = upper - lower;
    if lower == upper {
        lower
    } else if step.is_finite() {
        lower + step * place.fract()
    } else {
        lower * (1. - place.fract()) + upper * place.fract()
    }
}

/// 同じ回数なら、先に出たもの。
fn mode(values: &[f64]) -> Option<f64> {
    // 0 を足すと、-0 が 0 と同じになる
    let key = |v: f64| (v + 0.).to_bits();
    let mut counts = HashMap::new();
    values.iter().for_each(|v| *counts.entry(key(*v)).or_insert(0) += 1);
    let most = *counts.values().max()?;
    if most == 1 { None } else { values.iter().copied().find(|v| counts.get(&key(*v)) == Some(&most)) }
}

/// まとめの 1 項目。一覧の行とコマンドの答えは、どちらもここから作る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metric {
    Count,
    Sum,
    Mean,
    Median,
    Min,
    Max,
    Range,
    Variance,
    StdDeviation,
    PopulationVariance,
    PopulationStdDeviation,
    Q1,
    Q3,
    Mode,
    Product,
}

impl Metric {
    /// 一覧に並べる順。
    pub const ALL: [Self; 15] = [
        Self::Count,
        Self::Sum,
        Self::Mean,
        Self::Median,
        Self::Min,
        Self::Max,
        Self::Range,
        Self::Variance,
        Self::StdDeviation,
        Self::PopulationVariance,
        Self::PopulationStdDeviation,
        Self::Q1,
        Self::Q3,
        Self::Mode,
        Self::Product,
    ];

    /// 一覧の行の名前。積は桁が跳ねて読めないので、一覧には出さない。
    pub fn row(self) -> Option<&'static str> {
        Some(match self {
            Self::Count => "Count",
            Self::Sum => "Sum",
            Self::Mean => "Mean",
            Self::Median => "Median",
            Self::Min => "Min",
            Self::Max => "Max",
            Self::Range => "Range",
            Self::Variance => "Variance (sample)",
            Self::StdDeviation => "Std deviation (sample)",
            Self::PopulationVariance => "Variance (population)",
            Self::PopulationStdDeviation => "Std deviation (population)",
            Self::Q1 => "Q1 (25%)",
            Self::Q3 => "Q3 (75%)",
            Self::Mode => "Mode",
            Self::Product => return None,
        })
    }

    /// 値。定まらなければ、その理由。
    pub fn of(self, stats: &Statistics) -> Result<f64, &'static str> {
        const SPREAD: &str = "at least two numbers are needed for a sample spread";
        let spread = |value| if stats.count > 1 { Ok(value) } else { Err(SPREAD) };
        let value = match self {
            Self::Count => Ok(stats.count as f64),
            Self::Sum => Ok(stats.sum),
            Self::Mean => Ok(stats.mean),
            Self::Median => Ok(stats.median),
            Self::Min => Ok(stats.min),
            Self::Max => Ok(stats.max),
            Self::Range => Ok(stats.max - stats.min),
            Self::Variance => spread(stats.variance),
            Self::StdDeviation => spread(stats.stdev),
            Self::PopulationVariance => Ok(stats.population_variance),
            Self::PopulationStdDeviation => Ok(stats.population_stdev),
            Self::Q1 => Ok(stats.q1),
            Self::Q3 => Ok(stats.q3),
            Self::Mode => stats.mode.ok_or("no number appears more than once"),
            Self::Product if stats.product.is_finite() => Ok(stats.product),
            Self::Product => Err("the product is too large to be exact"),
        }?;
        if value.is_finite() { Ok(value) } else { Err(TOO_LARGE) }
    }

    /// エコー行に出す 1 行。
    pub fn describe(self, stats: &Statistics) -> Result<String, &'static str> {
        let value = grouped(self.of(stats)?);
        let name = match self {
            Self::Sum => return Ok(stats.summary()),
            Self::Count => return Ok(format!("Count: {value}")),
            Self::Variance => "Variance",
            Self::StdDeviation => "Std deviation",
            Self::Product => "Product",
            other => other.row().unwrap_or_default(),
        };
        Ok(format!("{name}: {value} ({})", counted(stats.count, "number")))
    }
}

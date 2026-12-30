//! 価格の並びの収益と、ローンの返済。

use crate::finite;
use crate::format::{counted, grouped, percent};
use crate::rewrite::round_half_up;
use crate::statistics::Statistics;

fn check_prices(prices: &[f64]) -> Result<(), String> {
    if prices.len() < 2 {
        return Err("at least two prices are needed".into());
    }
    if prices.iter().any(|p| *p <= 0.) {
        return Err("prices must all be greater than zero".into());
    }
    Ok(())
}

/// 通しての収益率。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Returns {
    pub total: f64,
    /// 1 期あたり。複利なので、期ごとの率の平均ではない。
    pub per_period: f64,
    pub periods: usize,
}

pub fn returns(prices: &[f64]) -> Result<Returns, String> {
    check_prices(prices)?;
    let periods = prices.len() - 1;
    let growth = finite(prices[periods] / prices[0])?;
    // 百分率で見せるので、100 倍しても収まること
    finite(growth * 100.)?;
    Ok(Returns { total: growth - 1., per_period: growth.powf(1. / periods as f64) - 1., periods })
}

/// 期ごとの収益率の標準偏差。
pub fn volatility(prices: &[f64]) -> Result<f64, String> {
    check_prices(prices)?;
    let returns: Vec<_> = prices.windows(2).map(|w| w[1] / w[0] - 1.).collect();
    let stats = Statistics::of(&returns).filter(|s| s.count > 1);
    let stdev = stats.ok_or("at least three prices are needed for a volatility")?.stdev;
    finite(stdev * 100.).map(|_| stdev)
}

/// いちばん深い下落。位置は 0 から。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawdown {
    pub depth: f64,
    pub peak: (usize, f64),
    pub trough: (usize, f64),
}

pub fn max_drawdown(prices: &[f64]) -> Result<Drawdown, String> {
    check_prices(prices)?;
    let mut peak = (0, prices[0]);
    let mut worst = Drawdown { depth: 0., peak, trough: peak };
    for here in prices.iter().copied().enumerate() {
        if here.1 > peak.1 {
            peak = here;
        }
        let depth = (peak.1 - here.1) / peak.1;
        if depth > worst.depth {
            worst = Drawdown { depth, peak, trough: here };
        }
    }
    Ok(worst)
}

/// 元利均等で返すローン。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loan {
    /// 毎月の額。切り捨てると最後に足りなくなるので、切り上げる。
    pub monthly: f64,
    pub total: f64,
    pub interest: f64,
    pub months: usize,
}

/// 年利は %、期間は年。
pub fn loan(principal: f64, rate: f64, years: f64) -> Result<Loan, String> {
    if principal <= 0. {
        return Err("the principal must be greater than zero".into());
    }
    if rate < 0. {
        return Err("the interest rate must not be negative".into());
    }
    if years <= 0. {
        return Err("the term must be greater than zero".into());
    }
    let months = round_half_up(years * 12.);
    if months < 1. {
        return Err("the term must cover at least one month".into());
    }
    let rate = rate / 100. / 12.;
    // 1 に足すと消えるほど小さい利率でも、残るように計算する
    let paid = -(-months * rate.ln_1p()).exp_m1();
    let exact = if paid == 0. { principal / months } else { principal * rate / paid };
    let monthly = exact.ceil();
    let total = monthly * months;
    if !total.is_finite() {
        return Err("the numbers are too large to compute a payment".into());
    }
    Ok(Loan { monthly, total, interest: total - principal, months: months as usize })
}

// --- 見せ方 ---

impl std::fmt::Display for Returns {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let periods = counted(self.periods, "period");
        write!(f, "Return: {} over {periods} ({} per period)", percent(self.total), percent(self.per_period))
    }
}

impl std::fmt::Display for Drawdown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let place = |(i, price): (usize, f64)| format!("{} at #{}", grouped(price), i + 1);
        let (peak, trough) = (place(self.peak), place(self.trough));
        write!(f, "Max drawdown: {} ({peak} to {trough})", percent(self.depth))
    }
}

impl std::fmt::Display for Loan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let months = counted(self.months, "month");
        let (monthly, total, interest) = (grouped(self.monthly), grouped(self.total), grouped(self.interest));
        write!(f, "Loan: {monthly} per month over {months} (total {total}, interest {interest})")
    }
}

//! 選んだ数の並びや文章を読んで、1 つの答えを出す。

use ::calc::{
    counted, gcd, grouped, lcm, loan, manuscript, max_drawdown, percent, returns, sequence, volatility,
};

use super::{ANSWERS, Answer, failed, give_here, selected, values};
use crate::command::{CommandResult, CommandSpec, Context};

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new(
        "calc-return-region",
        "Show the total and per-period return of the prices in the region",
        ANSWERS,
        |c| report(c, |prices| returns(prices).map(|r| Answer::new(r, r.total))),
    ),
    CommandSpec::new(
        "calc-volatility-region",
        "Show the standard deviation of the returns of the prices in the region",
        ANSWERS,
        |c| {
            report(c, |prices| {
                volatility(prices).map(|v| Answer::new(format!("Volatility: {} per period", percent(v)), v))
            })
        },
    ),
    CommandSpec::new(
        "calc-drawdown-region",
        "Show the deepest fall from a peak among the prices in the region",
        ANSWERS,
        |c| report(c, |prices| max_drawdown(prices).map(|d| Answer::new(d, d.depth))),
    ),
    CommandSpec::new(
        "calc-loan-region",
        "Show the monthly payment for a principal, a yearly rate and years",
        ANSWERS,
        |c| {
            report(c, |values| {
                let [principal, rate, years, ..] = values else {
                    return Err("select a principal, an annual rate in percent and a term in years".into());
                };
                loan(*principal, *rate, *years).map(|l| Answer::new(l, l.monthly))
            })
        },
    ),
    CommandSpec::new(
        "calc-gcd-region",
        "Show the greatest common divisor of the numbers in the region",
        ANSWERS,
        |c| report(c, |values| gcd(values).map(|found| of_all("GCD", found, values))),
    ),
    CommandSpec::new(
        "calc-lcm-region",
        "Show the least common multiple of the numbers in the region",
        ANSWERS,
        |c| report(c, |values| lcm(values).map(|found| of_all("LCM", found, values))),
    ),
    CommandSpec::new(
        "calc-sequence-region",
        "Guess the pattern of the numbers in the region and the next one",
        ANSWERS,
        |c| report(c, |values| sequence(values).map(|s| Answer::new(s, s.next))),
    ),
    CommandSpec::new(
        "calc-manuscript-region",
        "Show the manuscript sheets and reading time of the region",
        ANSWERS,
        |c| {
            let found = manuscript(&selected(c)?);
            let characters = found.characters as f64;
            give_here(c, Answer::new(found, characters))
        },
    ),
];

fn report(c: &mut Context<'_>, answer: impl FnOnce(&[f64]) -> Result<Answer, String>) -> CommandResult {
    let answer = answer(&values(c)?).map_err(failed)?;
    give_here(c, answer)
}

fn of_all(name: &str, found: f64, values: &[f64]) -> Answer {
    Answer::new(format!("{name}: {} ({})", grouped(found), counted(values.len(), "number")), found)
}

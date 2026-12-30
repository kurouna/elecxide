//! 選んだ数のまとめ。

use ::calc::{Metric, Statistics};

use super::{ANSWERS, Answer, LISTS, NO_NUMBERS, failed, give_here, give_list, values};
use crate::command::{CommandResult, CommandSpec, Context};

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("calc-sum-region", "Add up the numbers in the region", ANSWERS, |c| {
        metric(c, Metric::Sum)
    }),
    CommandSpec::new("calc-average-region", "Show the mean of the numbers in the region", ANSWERS, |c| {
        metric(c, Metric::Mean)
    }),
    CommandSpec::new("calc-median-region", "Show the median of the numbers in the region", ANSWERS, |c| {
        metric(c, Metric::Median)
    }),
    CommandSpec::new(
        "calc-stddev-region",
        "Show the sample standard deviation of the numbers in the region",
        ANSWERS,
        |c| metric(c, Metric::StdDeviation),
    ),
    CommandSpec::new("calc-max-region", "Show the largest number in the region", ANSWERS, |c| {
        metric(c, Metric::Max)
    }),
    CommandSpec::new("calc-min-region", "Show the smallest number in the region", ANSWERS, |c| {
        metric(c, Metric::Min)
    }),
    CommandSpec::new("calc-count-region", "Show how many numbers the region has", ANSWERS, |c| {
        metric(c, Metric::Count)
    }),
    CommandSpec::new("calc-product-region", "Multiply the numbers in the region together", ANSWERS, |c| {
        metric(c, Metric::Product)
    }),
    CommandSpec::new(
        "calc-variance-region",
        "Show the sample variance of the numbers in the region",
        ANSWERS,
        |c| metric(c, Metric::Variance),
    ),
    CommandSpec::new("calc-mode-region", "Show the most frequent number in the region", ANSWERS, |c| {
        metric(c, Metric::Mode)
    }),
    CommandSpec::new(
        "calc-stats-region",
        "List the count, mean, median, spread and quartiles of the region",
        LISTS,
        |c| {
            let stats = statistics(c)?;
            give_list(c, "*Calc Statistics*", &stats.report());
            c.editor.features.calc.remember(Some(stats.sum));
            c.echo(stats.summary());
            Ok(())
        },
    ),
];

fn statistics(c: &mut Context<'_>) -> Result<Statistics, String> {
    Ok(Statistics::of(&values(c)?).ok_or(NO_NUMBERS)?)
}

fn metric(c: &mut Context<'_>, metric: Metric) -> CommandResult {
    let stats = statistics(c)?;
    let message = metric.describe(&stats).map_err(failed)?;
    give_here(c, Answer::new(message, metric.of(&stats).map_err(failed)?))
}

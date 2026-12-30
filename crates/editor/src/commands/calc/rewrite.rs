//! 選んだ数を、1 つずつ書き換える。変わった所だけを、1 回の undo で。

use ::calc::{
    Base, Column, Number, Rewrite, convert, counted, cumulative, differences, evaluate, factorize, number,
    numbers, percentages, residues, rewrite, rounded, scaled, square_meters, tax_excluded, tax_included,
    to_fraction, tsubo, withholding, z_scores,
};
use constants::calc::TAX_PERCENT;

use super::{NO_NUMBERS, expression, failed, not_rectangle, selected};
use crate::command::{ArgSpec, Ask, CommandResult, CommandSpec, Context, Prefix};
use crate::commands::EDITS_REGION;
use crate::editor::Editor;
use crate::model::doc::Point;
use crate::model::undo::EditKind;

const fn spec(
    name: &'static str,
    doc: &'static str,
    run: fn(&mut Context<'_>) -> CommandResult,
) -> CommandSpec {
    CommandSpec::new(name, doc, EDITS_REGION, run).requires(not_rectangle)
}

pub(super) const COMMANDS: &[CommandSpec] = &[
    spec("calc-hex-region", "Rewrite the whole numbers in the region as hexadecimal", |c| {
        to_base(c, Base::Hexadecimal)
    }),
    spec("calc-binary-region", "Rewrite the whole numbers in the region as binary", |c| {
        to_base(c, Base::Binary)
    }),
    spec("calc-octal-region", "Rewrite the whole numbers in the region as octal", |c| {
        to_base(c, Base::Octal)
    }),
    spec("calc-decimal-region", "Rewrite the whole numbers in the region as plain decimal", |c| {
        to_base(c, Base::Decimal)
    }),
    spec("calc-percentage-region", "Rewrite each number as its share of the total in percent", |c| {
        column(c, "percentages", percentages)
    }),
    spec("calc-difference-region", "Rewrite each number as the change from the previous one", |c| {
        column(c, "differences", differences)
    }),
    spec("calc-cumulative-region", "Rewrite each number as a running total", |c| {
        column(c, "running totals", cumulative)
    }),
    spec("calc-normalize-region", "Rewrite each number as a z-score, centred on the mean", |c| {
        column(c, "z-scores", z_scores)
    }),
    spec("calc-round-region", "Round each number to the decimals given by the prefix argument", |c| {
        let digits = if let Some(Prefix::Number(n)) = c.prefix { n } else { 0 };
        column(c, "rounded numbers", |values| rounded(values, digits))
    }),
    spec("calc-tsubo-region", "Convert areas from square metres to tsubo", |c| column(c, "tsubo", tsubo)),
    spec("calc-square-meter-region", "Convert areas from tsubo to square metres", |c| {
        column(c, "square metres", square_meters)
    }),
    spec("calc-tax-included-region", "Add tax at 10%, or at the rate of the prefix argument", |c| {
        let rate = tax_rate(c)?;
        column(c, "tax-included amounts", |values| tax_included(values, rate))
    })
    .args(TAX_RATE)
    .requires(has_numbers),
    spec("calc-tax-excluded-region", "Take off tax at 10%, or at the rate of the prefix argument", |c| {
        let rate = tax_rate(c)?;
        column(c, "tax-excluded amounts", |values| tax_excluded(values, rate))
    })
    .args(TAX_RATE)
    .requires(has_numbers),
    spec("calc-withholding-region", "Replace fees with the Japanese withholding tax on them", |c| {
        column(c, "withholding tax", withholding)
    }),
    spec("calc-scale-region", "Multiply each number by a factor you type", |c| {
        let factor = typed(c)?;
        let (written, left) = write_column(c, "scaling", |values| scaled(values, factor))?;
        c.echo(format!("Multiplied {} by {}{}", counted(written, "number"), number(factor), skipped(left)));
        Ok(())
    })
    .args(&[expression(FACTOR, |_| "Multiply by: ".into())])
    .requires(has_numbers),
    spec("calc-mod-region", "Replace each whole number with its residue for a modulus you type", |c| {
        let modulus = typed(c)?;
        column(c, &format!("residues mod {}", number(modulus)), |values| residues(values, modulus))
    })
    .args(&[expression(FACTOR, |_| "Modulo: ".into())
        .check(|ask, typed| accept(ask, typed, |modulus| residues(&[0.], modulus)))])
    .requires(has_numbers),
    spec("calc-factorize-region", "Rewrite each whole number as a product of primes", |c| {
        notation(c, "prime factors", |value| {
            factorize(value).ok().filter(|f| !f.primes.is_empty()).map(|f| f.to_string())
        })
    }),
    spec("calc-fraction-region", "Rewrite each decimal as the simplest fraction that matches it", |c| {
        notation(c, "fractions", |value| {
            // 整数と、小さな分母では書けない小数は残す
            let (n, d) = to_fraction(value).filter(|(_, d)| *d != 1.)?;
            Some(format!("{n}/{d}"))
        })
    }),
];

/// 尋ねるのは、`C-u` だけのとき。
const TAX_RATE: &[ArgSpec] = &[expression("calc-tax", |_| "Tax rate (%): ".into())
    .check(|ask, typed| accept(ask, typed, |rate| tax_included(&[0.], rate)))
    .needed(|ask| matches!(ask.prefix, Some(Prefix::Universal(_))))];

/// 掛ける数や法を尋ねるときの履歴。
const FACTOR: &str = "calc-factor";

/// 式の値が `compute` に使えるときだけ受ける。
fn accept(ask: &Ask<'_>, typed: String, compute: fn(f64) -> Column) -> Result<String, String> {
    compute(evaluate(&typed, ask.editor.features.calc.answer)?).map(|_| typed)
}

fn tax_rate(c: &Context<'_>) -> Result<f64, String> {
    match c.prefix {
        Some(Prefix::Universal(_)) => typed(c),
        Some(Prefix::Number(rate)) => Ok(rate as f64),
        None => Ok(TAX_PERCENT),
    }
}

/// 尋ねた式の値。
fn typed(c: &Context<'_>) -> Result<f64, String> {
    evaluate(c.arg(0), c.editor.features.calc.answer)
}

/// 答えさせてから断らないよう、尋ねる前に確かめる。
fn has_numbers(editor: &Editor) -> CommandResult {
    not_rectangle(editor)?;
    let text = editor.buffer().text();
    let region = editor.view().region(text).unwrap_or_default();
    if numbers(&text.slice(region)).is_empty() { Err(NO_NUMBERS.into()) } else { Ok(()) }
}

/// 位置は、選択の始まりから数えたもの。
fn write(c: &mut Context<'_>, done: Rewrite) {
    let mut doc = c.doc();
    let start = doc.region().map_or(0, |r| r.start);
    let edits: Vec<_> =
        done.edits.into_iter().map(|(r, with)| (start + r.start..start + r.end, with)).collect();
    doc.edit(&edits, EditKind::Paste, Point::After);
}

fn skipped(count: usize) -> String {
    if count > 0 { format!(", {count} skipped") } else { String::new() }
}

fn to_base(c: &mut Context<'_>, base: Base) -> CommandResult {
    let done = convert(&selected(c)?, base);
    let (count, left) = (done.edits.len(), done.skipped);
    if count == 0 && left > 0 {
        return Err(failed(format_args!("{} too large to convert", counted(left, "number"))));
    }
    if count == 0 {
        return Err(failed(format_args!("nothing to convert to {}", base.name())));
    }
    write(c, done);
    c.echo(format!("Converted {} to {}{}", counted(count, "number"), base.name(), skipped(left)));
    Ok(())
}

fn numbers_of(text: &str) -> Result<Vec<Number>, String> {
    let found = numbers(text);
    if found.is_empty() { Err(NO_NUMBERS.into()) } else { Ok(found) }
}

/// 列として計算し直す。書き直した数と、残した数を返す。
fn write_column(
    c: &mut Context<'_>,
    label: &str,
    compute: impl FnOnce(&[f64]) -> Column,
) -> Result<(usize, usize), String> {
    let text = selected(c)?;
    let found = numbers_of(&text)?;
    let values: Vec<_> = found.iter().map(|n| n.value).collect();
    let column = compute(&values).map_err(failed)?;
    let done =
        rewrite(&text, &found, |i, _| column.get(i).copied().flatten().filter(|v| v.is_finite()).map(number));
    if done.edits.is_empty() {
        return Err(failed(format_args!("nothing changed ({label})")));
    }
    let left = done.skipped;
    write(c, done);
    Ok((found.len() - left, left))
}

fn column(c: &mut Context<'_>, label: &str, compute: impl FnOnce(&[f64]) -> Column) -> CommandResult {
    let (written, left) = write_column(c, label, compute)?;
    c.echo(format!("Rewrote {} as {label}{}", counted(written, "number"), skipped(left)));
    Ok(())
}

/// 値を変えずに、別の書き方にする。
fn notation(c: &mut Context<'_>, label: &str, write_as: fn(f64) -> Option<String>) -> CommandResult {
    let text = selected(c)?;
    let done = rewrite(&text, &numbers_of(&text)?, |_, value| write_as(value));
    let (count, left) = (done.edits.len(), done.skipped);
    if count == 0 && left > 0 {
        return Err(failed(format_args!("{} could not be written as {label}", counted(left, "number"))));
    }
    if count == 0 {
        return Err(failed(format_args!("nothing changed ({label})")));
    }
    write(c, done);
    c.echo(format!("Rewrote {} as {label}{}", counted(count, "number"), skipped(left)));
    Ok(())
}

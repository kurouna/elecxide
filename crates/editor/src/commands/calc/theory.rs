//! 選んだ数の性質を調べる。

use ::calc::{
    ContinuedFraction, Rational, bezout, binomial, counted, identify, inverse, number, number_theory, plain,
    rationals,
};

use super::{ANSWERS, Answer, LISTS, NO_NUMBERS, failed, give_here, give_list, selected, values};
use crate::command::{CommandResult, CommandSpec, Context};

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new(
        "calc-exact-region",
        "Add up the fractions and decimals in the region without rounding",
        ANSWERS,
        exact,
    ),
    CommandSpec::new(
        "calc-identify-region",
        "Find a closed form that matches the first number in the region",
        ANSWERS,
        |c| {
            let value = first(c)?;
            let forms = identify(value);
            let best = forms
                .first()
                .ok_or_else(|| failed(format_args!("no closed form found for {}", number(value))))?;
            let (message, written) = (format!("{} = {}", number(value), forms.join(" = ")), best.clone());
            give_here(c, Answer { message, written, value: Some(value) })
        },
    ),
    CommandSpec::new(
        "calc-continued-fraction-region",
        "Expand the first number in the region as a continued fraction",
        ANSWERS,
        |c| {
            let value = first(c)?;
            let expanded = ContinuedFraction::of(value);
            let (n, d) = expanded.convergents.last().copied().unwrap_or((value, 1.));
            let written = expanded.to_string();
            let message = format!("{} = {written} (best {}/{})", number(value), plain(n), plain(d));
            give_here(c, Answer { message, written, value: Some(value) })
        },
    ),
    CommandSpec::new(
        "calc-number-theory-region",
        "List the divisors, totient and Moebius value of each whole number",
        LISTS,
        |c| {
            let values = values(c)?;
            give_list(c, "*Calc Number Theory*", &number_theory(&values));
            c.echo(format!("Number theory: {}", counted(values.len(), "number")));
            Ok(())
        },
    ),
    CommandSpec::new(
        "calc-bezout-region",
        "Solve a x + b y = gcd for two numbers, with the modular inverse",
        ANSWERS,
        |c| {
            let [a, b] = pair(c)?;
            let found = bezout(a, b).map_err(failed)?;
            let inverse = inverse(a, b);
            let (a, b) = (number(a), number(b));
            let mut message =
                format!("gcd({a}, {b}) = {} = {a} * {} + {b} * {}", found.gcd, found.x, found.y);
            if let Ok(inverse) = inverse {
                message += &format!(", inverse of {a} mod {b} is {inverse}");
            }
            give_here(c, Answer { message, written: found.gcd.to_string(), value: Some(found.gcd as f64) })
        },
    ),
    CommandSpec::new(
        "calc-binomial-region",
        "Show the exact binomial coefficient of the two numbers in the region",
        ANSWERS,
        |c| {
            let [n, k] = pair(c)?;
            let written = binomial(n, k).map_err(failed)?.to_string();
            let message = format!("C({}, {}) = {written}", number(n), number(k));
            // 桁が多く、倍精度では正確に表せない
            give_here(c, Answer { message, written, value: None })
        },
    ),
];

fn exact(c: &mut Context<'_>) -> CommandResult {
    let found = rationals(&selected(c)?).map_err(failed)?;
    if found.is_empty() {
        return Err(NO_NUMBERS.into());
    }
    let sum = Rational::sum(&found).map_err(failed)?;
    let (written, near) = (sum.to_string(), sum.to_f64());
    let about = if sum.is_whole() || near.is_infinite() {
        String::new()
    } else {
        format!(", about {}", number(near))
    };
    let message = format!("Exact sum: {written} ({}{about})", counted(found.len(), "number"));
    give_here(c, Answer { message, written, value: Some(near) })
}

fn first(c: &mut Context<'_>) -> Result<f64, String> {
    Ok(*values(c)?.first().ok_or(NO_NUMBERS)?)
}

fn pair(c: &mut Context<'_>) -> Result<[f64; 2], String> {
    if let [a, b, ..] = values(c)?.as_slice() {
        Ok([*a, *b])
    } else {
        Err(failed("select two whole numbers"))
    }
}

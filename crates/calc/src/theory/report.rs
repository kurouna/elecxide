//! 整数の性質の一覧。

use super::integers::{Factors, Perfection, factorize};
use crate::format::plain;

/// 見出しと、右に寄せるか。
const COLUMNS: [(&str, bool); 7] = [
    ("n", true),
    ("factorization", false),
    ("τ", true),
    ("σ", true),
    ("φ", true),
    ("μ", true),
    ("notes", false),
];

/// 1 行に 1 つずつ、桁をそろえて並べる。扱えない数も、理由を書いて残す。
pub fn number_theory(values: &[f64]) -> String {
    let mut rows = vec![COLUMNS.map(|(name, _)| name.to_owned())];
    rows.extend(values.iter().map(|v| row(*v)));
    let width = |i: usize| rows.iter().map(|row| row[i].chars().count()).max().unwrap_or(0);
    let widths: [usize; COLUMNS.len()] = std::array::from_fn(width);
    let line = |row: &[String; COLUMNS.len()]| {
        let cells = row.iter().zip(widths).zip(COLUMNS).map(|((cell, width), (_, is_right))| {
            if is_right { format!("{cell:>width$}") } else { format!("{cell:width$}") }
        });
        let line = cells.collect::<Vec<_>>().join("  ");
        line.trim_end().to_owned() + "\n"
    };
    rows.iter().map(line).collect()
}

fn row(value: f64) -> [String; COLUMNS.len()] {
    let factors = match factorize(value) {
        Ok(factors) if value >= 1. => factors,
        refused => {
            let reason = refused.err().unwrap_or("not a positive whole number".into());
            let mut row = [const { String::new() }; COLUMNS.len()];
            (row[0], row[1]) = (plain(value), format!("({reason})"));
            return row;
        }
    };
    [
        plain(value),
        if factors.primes.is_empty() { "-".into() } else { factors.to_string() },
        factors.divisor_count().to_string(),
        factors.divisor_sum().to_string(),
        factors.totient().to_string(),
        factors.moebius().to_string(),
        notes(&factors),
    ]
}

fn notes(factors: &Factors) -> String {
    let perfection = match factors.perfection() {
        Perfection::Perfect => "perfect",
        Perfection::Abundant => "abundant",
        Perfection::Deficient => "deficient",
    };
    format!("{}{perfection}", if factors.is_prime() { "prime " } else { "" })
}

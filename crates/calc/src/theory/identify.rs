//! 小数がどの式の値かを当てる。

use std::f64::consts::{E, EULER_GAMMA, GOLDEN_RATIO, PI};

use constants::calc::{CLOSED_FORM_MAX_DENOMINATOR, CLOSED_FORM_TOLERANCE, CLOSED_FORMS_SHOWN};

use super::continued::ContinuedFraction;
use crate::format::plain;

/// 分母の上限までの分数を探すのに十分な項の数。
const TERMS: usize = 20;

/// 有理数倍かを確かめる定数。
fn constants() -> impl Iterator<Item = (String, f64)> {
    let named = [
        ("1", 1.),
        ("pi", PI),
        ("e", E),
        ("phi", GOLDEN_RATIO),
        ("gamma", EULER_GAMMA),
        ("pi^2", PI.powi(2)),
        ("pi^3", PI.powi(3)),
        ("sqrt(pi)", PI.sqrt()),
    ];
    let named = named.into_iter().map(|(name, value)| (name.to_owned(), value));
    let square_roots = [2., 3., 5., 6., 7., 10., 11., 13.].map(|n: f64| (format!("sqrt({n})"), n.sqrt()));
    let cube_roots = [2., 3., 5.].map(|n: f64| (format!("{n}^(1/3)"), n.cbrt()));
    let logs = [2., 3., 5., 7., 10.].map(|n: f64| (format!("ln({n})"), n.ln()));
    named.chain(square_roots).chain(cube_roots).chain(logs)
}

/// 値の合う式。分母の小さいものから。
pub fn identify(value: f64) -> Vec<String> {
    if value == 0. || !value.is_finite() {
        return Vec::new();
    }
    let tolerance = CLOSED_FORM_TOLERANCE * value.abs().max(1.);
    let mut found: Vec<_> = constants()
        .filter_map(|(name, constant)| {
            let error = |(p, q): (f64, f64)| (p / q * constant - value).abs();
            let expanded = ContinuedFraction::expand(value / constant, TERMS);
            let fits = |&(p, q): &(f64, f64)| {
                q <= CLOSED_FORM_MAX_DENOMINATOR && p != 0. && error((p, q)) <= tolerance
            };
            let (p, q) = expanded.convergents.into_iter().find(fits)?;
            Some((q, error((p, q)), render(&name, p, q)))
        })
        .collect();
    found.sort_by(|(q, error, _), (r, other, _)| q.total_cmp(r).then(error.total_cmp(other)));
    found.into_iter().take(CLOSED_FORMS_SHOWN).map(|(_, _, text)| text).collect()
}

/// `-3*pi/4` のような形。
fn render(name: &str, p: f64, q: f64) -> String {
    let over = if q == 1. { String::new() } else { format!("/{}", plain(q)) };
    let times = match (name, p) {
        ("1", _) => plain(p),
        (_, 1.) => name.into(),
        (_, -1.) => format!("-{name}"),
        _ => format!("{}*{name}", plain(p)),
    };
    times + &over
}

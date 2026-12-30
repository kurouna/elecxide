//! 数列の見立て。

use crate::finite;
use crate::format::number;

/// 多項式と見なす次数の上限。高くすると、どんな並びにも式が当てはまる。
const MAX_DEGREE: usize = 6;

/// 見立てた規則。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pattern {
    Constant,
    Arithmetic { difference: f64 },
    Geometric { ratio: f64 },
    Polynomial { degree: usize },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sequence {
    pub pattern: Pattern,
    pub next: f64,
}

pub fn sequence(values: &[f64]) -> Result<Sequence, String> {
    let (&[first, ..], &[.., last]) = (values, values) else { return Err(TOO_FEW.into()) };
    if values.len() < 3 {
        return Err(TOO_FEW.into());
    }
    let noise = noise(values);
    if is_constant(values, noise) {
        return Ok(Sequence { pattern: Pattern::Constant, next: first });
    }
    let differences = differences(values);
    // 溢れた差どうしは「同じ」に見えてしまう
    differences.iter().try_for_each(|d| finite(*d).map(drop))?;
    if is_constant(&differences, noise) {
        let difference = differences[0];
        let next = finite(last + difference)?;
        return Ok(Sequence { pattern: Pattern::Arithmetic { difference }, next });
    }
    if values.iter().all(|v| *v != 0.) {
        let ratios: Vec<_> = values.windows(2).map(|w| w[1] / w[0]).collect();
        ratios.iter().try_for_each(|r| finite(*r).map(drop))?;
        if is_constant(&ratios, 0.) {
            let ratio = ratios[0];
            return Ok(Sequence { pattern: Pattern::Geometric { ratio }, next: finite(last * ratio)? });
        }
    }
    let found = polynomial(last, differences, noise).ok_or("the numbers do not follow a simple pattern")?;
    finite(found.next).map(|_| found)
}

const TOO_FEW: &str = "at least three numbers are needed to guess a sequence";

/// 差を取り続けて、すべて同じになれば多項式。次の項は、各段の最後の差の合計になる。
fn polynomial(last: f64, mut level: Vec<f64>, noise: f64) -> Option<Sequence> {
    let mut next = last + level.last()?;
    for degree in 2..=MAX_DEGREE {
        // 残り 1 つの差は、何でも「すべて同じ」になってしまう
        if level.len() < 3 {
            break;
        }
        level = differences(&level);
        next += level.last()?;
        if is_constant(&level, noise) {
            return Some(Sequence { pattern: Pattern::Polynomial { degree }, next });
        }
    }
    None
}

fn differences(values: &[f64]) -> Vec<f64> {
    values.windows(2).map(|w| w[1] - w[0]).collect()
}

/// 引き算を重ねた値に残りうる、2 進の小数の誤差。元の数の大きさで決まり、差が小さくても小さくならない。
fn noise(values: &[f64]) -> f64 {
    let largest = values.iter().fold(0., |max: f64, v| max.max(v.abs()));
    largest * f64::EPSILON * f64::from(1 << MAX_DEGREE)
}

/// `noise` までの違いは見逃す。
fn is_constant(values: &[f64], noise: f64) -> bool {
    let same = |a: f64, b: f64| (a - b).abs() <= (1e-9 * a.abs().max(b.abs())).max(noise);
    values.iter().all(|v| same(*v, values[0]))
}

impl std::fmt::Display for Sequence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let pattern = match self.pattern {
            Pattern::Constant => "constant (every term is the same)".into(),
            Pattern::Arithmetic { difference } => format!("arithmetic (difference {})", number(difference)),
            Pattern::Geometric { ratio } => format!("geometric (ratio {})", number(ratio)),
            Pattern::Polynomial { degree } => format!("polynomial (degree {degree})"),
        };
        write!(f, "Sequence: {pattern}, next {}", number(self.next))
    }
}

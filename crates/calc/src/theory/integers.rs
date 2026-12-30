//! 整数の性質。丸められた数からは答えを作らず、断る。

use constants::calc::{BINOMIAL_MAX_STEPS, MAX_FACTORIZED};

use super::natural::Natural;
use crate::{MAX_SAFE, whole};

const NOT_WHOLE: &str = "both numbers must be whole numbers";
pub(crate) const NOT_A_MODULUS: &str = "the modulus must be a whole number of 2 or more";

/// 整数どうしの最大公約数。
pub(crate) fn gcd2(a: f64, b: f64) -> f64 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0. {
        (a, b) = (b, a % b);
    }
    a
}

/// 整数どうしの最小公倍数。大きければ丸められる。
pub(crate) fn lcm2(a: f64, b: f64) -> f64 {
    if a == 0. || b == 0. { 0. } else { (a / gcd2(a, b) * b).abs() }
}

fn check(values: &[f64]) -> Result<(), String> {
    match values {
        [] => Err("no numbers to work with".into()),
        _ if values.iter().any(|v| whole(*v).is_none()) => Err("every number must be a whole number".into()),
        _ => Ok(()),
    }
}

pub fn gcd(values: &[f64]) -> Result<f64, String> {
    check(values)?;
    Ok(values.iter().copied().fold(0., gcd2))
}

pub fn lcm(values: &[f64]) -> Result<f64, String> {
    check(values)?;
    if values.contains(&0.) {
        return Ok(0.);
    }
    values.iter().try_fold(1., |all, v| {
        let all = lcm2(all, *v);
        if all > MAX_SAFE {
            Err("the least common multiple is too large to be exact".into())
        } else {
            Ok(all)
        }
    })
}

/// 素因数分解。0 と ±1 には素因数が無い。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Factors {
    value: i64,
    /// 素数と、その指数。小さい順。
    pub primes: Vec<(u64, u32)>,
}

pub fn factorize(value: f64) -> Result<Factors, String> {
    let value = whole(value).ok_or("only whole numbers can be factorized")?;
    if value.abs() > MAX_FACTORIZED {
        return Err("the number is too large to factorize here".into());
    }
    let mut rest = value.unsigned_abs();
    let mut primes = Vec::new();
    let mut p = 2;
    while p * p <= rest {
        let mut exponent = 0;
        while rest.is_multiple_of(p) {
            rest /= p;
            exponent += 1;
        }
        if exponent > 0 {
            primes.push((p, exponent));
        }
        p += if p == 2 { 1 } else { 2 };
    }
    if rest > 1 {
        primes.push((rest, 1));
    }
    Ok(Factors { value, primes })
}

/// 約数の和と自分自身の比べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Perfection {
    Perfect,
    Abundant,
    Deficient,
}

/// 正の整数についてだけ意味を持つ。
impl Factors {
    pub fn is_prime(&self) -> bool {
        self.value > 1 && matches!(self.primes[..], [(_, 1)])
    }

    /// 約数の個数 (τ)。
    pub fn divisor_count(&self) -> u64 {
        self.primes.iter().map(|(_, e)| u64::from(e + 1)).product()
    }

    /// 約数の和 (σ)。
    pub fn divisor_sum(&self) -> u64 {
        self.primes.iter().map(|(p, e)| (0..*e).fold(1, |sum, _| sum * p + 1)).product()
    }

    /// 互いに素な数の個数 (φ)。
    pub fn totient(&self) -> u64 {
        self.primes.iter().map(|(p, e)| p.pow(e - 1) * (p - 1)).product()
    }

    /// メビウスの μ。
    pub fn moebius(&self) -> i64 {
        if self.primes.iter().any(|(_, e)| *e > 1) {
            0
        } else if self.primes.len().is_multiple_of(2) {
            1
        } else {
            -1
        }
    }

    pub fn perfection(&self) -> Perfection {
        match self.divisor_sum().cmp(&(2 * self.value.unsigned_abs())) {
            std::cmp::Ordering::Equal => Perfection::Perfect,
            std::cmp::Ordering::Greater => Perfection::Abundant,
            std::cmp::Ordering::Less => Perfection::Deficient,
        }
    }
}

impl std::fmt::Display for Factors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.primes.is_empty() {
            return write!(f, "{}", self.value);
        }
        let power = |(p, e): &(u64, u32)| if *e == 1 { p.to_string() } else { format!("{p}^{e}") };
        let powers: Vec<_> = self.primes.iter().map(power).collect();
        write!(f, "{}{}", if self.value < 0 { "-1 * " } else { "" }, powers.join(" * "))
    }
}

/// `a x + b y = gcd` の解。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bezout {
    pub gcd: i64,
    pub x: i64,
    pub y: i64,
}

pub fn bezout(a: f64, b: f64) -> Result<Bezout, String> {
    let (a, b) = whole(a).zip(whole(b)).ok_or(NOT_WHOLE)?;
    let mut old = Bezout { gcd: a, x: 1, y: 0 };
    let mut now = Bezout { gcd: b, x: 0, y: 1 };
    while now.gcd != 0 {
        let q = old.gcd / now.gcd;
        let next = Bezout { gcd: old.gcd - q * now.gcd, x: old.x - q * now.x, y: old.y - q * now.y };
        (old, now) = (now, next);
    }
    Ok(if old.gcd < 0 { Bezout { gcd: -old.gcd, x: -old.x, y: -old.y } } else { old })
}

/// `a` に掛けると、`modulus` で割った余りが 1 になる数。
pub fn inverse(a: f64, modulus: f64) -> Result<i64, String> {
    let Bezout { gcd, x, .. } = bezout(a, modulus)?;
    let modulus = whole(modulus).filter(|m| *m >= 2).ok_or(NOT_A_MODULUS)?;
    if gcd != 1 {
        return Err(format!("{a} and {modulus} are not coprime, so there is no inverse"));
    }
    Ok(x.rem_euclid(modulus))
}

/// `n` 個から `k` 個を選ぶ組み合わせの数。
pub fn binomial(n: f64, k: f64) -> Result<Natural, String> {
    let (n, k) = whole(n).zip(whole(k)).ok_or(NOT_WHOLE)?;
    if n < 0 || k < 0 {
        return Err("neither number may be negative".into());
    }
    if k > n {
        return Err("the lower number must not exceed the upper one".into());
    }
    let steps = k.min(n - k);
    if steps > BINOMIAL_MAX_STEPS {
        return Err(format!("the lower number must be within {BINOMIAL_MAX_STEPS} of 0 or of the upper one"));
    }
    let mut result = Natural::from(1);
    for i in 0..steps {
        result.scale((n - i).unsigned_abs(), 0);
        // ここまでが二項係数なので、必ず割り切れる
        result.divide(i as u32 + 1);
    }
    Ok(result)
}

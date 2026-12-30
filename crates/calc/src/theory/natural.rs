//! 桁の数に限りの無い自然数。二項係数と、正確な分数の和に使う。

use std::cmp::Ordering;
use std::fmt;

/// 10 進の読み書きで、1 度に扱う桁の数。`u32` に収まるいちばん大きいもの。
const CHUNK: usize = 9;
const CHUNK_VALUE: u32 = 1_000_000_000;

/// 32 ビットずつ、小さい桁から。いちばん上の桁は 0 にしない。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Natural(Vec<u32>);

fn low(n: u64) -> u32 {
    n as u32
}

impl From<u64> for Natural {
    fn from(n: u64) -> Self {
        Self::trimmed(vec![low(n), low(n >> 32)])
    }
}

impl Natural {
    fn trimmed(mut limbs: Vec<u32>) -> Self {
        let len = limbs.iter().rposition(|l| *l != 0).map_or(0, |last| last + 1);
        limbs.truncate(len);
        Self(limbs)
    }

    /// 10 進の数字だけの列。
    pub fn parse(digits: &str) -> Option<Self> {
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mut n = Self::default();
        let mut rest = digits;
        while !rest.is_empty() {
            // 端数は頭に置き、後ろは決まった長さで読む
            let (chunk, tail) = rest.split_at((rest.len() - 1) % CHUNK + 1);
            n.scale(CHUNK_VALUE.into(), chunk.parse().ok()?);
            rest = tail;
        }
        Some(n)
    }

    /// `radix` 進の数字だけの列。
    pub fn from_digits(digits: &str, radix: u32) -> Option<Self> {
        let mut n = Self::default();
        for c in digits.chars() {
            n.scale(radix.into(), c.to_digit(radix)?);
        }
        Some(n)
    }

    pub fn power_of_ten(exponent: usize) -> Self {
        let mut n = Self::from(1);
        for _ in 0..exponent / CHUNK {
            n.scale(CHUNK_VALUE.into(), 0);
        }
        n.scale(10u64.pow((exponent % CHUNK) as u32), 0);
        n
    }

    pub fn is_zero(&self) -> bool {
        self.0.is_empty()
    }

    pub fn is_one(&self) -> bool {
        self.0 == [1]
    }

    /// 0 でない `by` を掛けて、`add` を足す。
    pub(super) fn scale(&mut self, by: u64, add: u32) {
        let mut carry = u128::from(add);
        for limb in &mut self.0 {
            carry += u128::from(*limb) * u128::from(by);
            *limb = carry as u32;
            carry >>= 32;
        }
        while carry > 0 {
            self.0.push(carry as u32);
            carry >>= 32;
        }
    }

    /// `by` で割り、余りを返す。
    pub(super) fn divide(&mut self, by: u32) -> u32 {
        let by = u64::from(by);
        let mut rest = 0;
        for limb in self.0.iter_mut().rev() {
            let here = (rest << 32) | u64::from(*limb);
            *limb = low(here / by);
            rest = here % by;
        }
        *self = Self::trimmed(std::mem::take(&mut self.0));
        low(rest)
    }

    pub fn plus(&self, other: &Self) -> Self {
        let (long, short) = if self.0.len() < other.0.len() { (other, self) } else { (self, other) };
        let mut carry = 0;
        let shorts = short.0.iter().copied().chain(std::iter::repeat(0));
        let mut sum: Vec<_> = long
            .0
            .iter()
            .zip(shorts)
            .map(|(a, b)| {
                carry += u64::from(*a) + u64::from(b);
                let limb = low(carry);
                carry >>= 32;
                limb
            })
            .collect();
        sum.push(low(carry));
        Self::trimmed(sum)
    }

    /// 差の大きさ。
    pub fn difference(&self, other: &Self) -> Self {
        let (large, small) = if self < other { (other, self) } else { (self, other) };
        let mut borrow = false;
        let smalls = small.0.iter().copied().chain(std::iter::repeat(0));
        let limbs = large.0.iter().zip(smalls).map(|(a, b)| {
            let (limb, first) = a.overflowing_sub(b);
            let (limb, second) = limb.overflowing_sub(borrow.into());
            borrow = first || second;
            limb
        });
        Self::trimmed(limbs.collect())
    }

    pub fn times(&self, other: &Self) -> Self {
        let mut product = vec![0; self.0.len() + other.0.len()];
        for (i, a) in self.0.iter().enumerate() {
            let mut carry = 0;
            for (j, b) in other.0.iter().enumerate() {
                carry += u64::from(*a) * u64::from(*b) + u64::from(product[i + j]);
                product[i + j] = low(carry);
                carry >>= 32;
            }
            product[i + other.0.len()] = low(carry);
        }
        Self::trimmed(product)
    }

    /// 商と余り。0 では割れない。
    pub fn divided(&self, by: &Self) -> Option<(Self, Self)> {
        match by.0[..] {
            [] => None,
            _ if self < by => Some((Self::default(), self.clone())),
            [small] => {
                let mut quotient = self.clone();
                let rest = quotient.divide(small);
                Some((quotient, Self::from(u64::from(rest))))
            }
            _ => Some(self.long_division(by)),
        }
    }

    /// 筆算 (Knuth の Algorithm D)。`by` は 2 桁以上で、`self` より大きくない。
    fn long_division(&self, by: &Self) -> (Self, Self) {
        // 割る数の頭のビットを立てると、商の見当が 2 つしか外れない
        let shift = by.0[by.0.len() - 1].leading_zeros() as usize;
        let divisor = by.raised(shift).0;
        let mut rest = self.raised(shift).0;
        rest.resize(self.0.len() + 1, 0);
        let len = divisor.len();
        let (top, second) = (u64::from(divisor[len - 1]), u64::from(divisor[len - 2]));
        let mut quotient = vec![0; rest.len() - len];
        for at in (0..quotient.len()).rev() {
            let head = (u64::from(rest[at + len]) << 32) | u64::from(rest[at + len - 1]);
            let mut guess = (head / top).min(u64::from(u32::MAX));
            let mut left = head - guess * top;
            while left >> 32 == 0 && guess * second > (left << 32 | u64::from(rest[at + len - 2])) {
                guess -= 1;
                left += top;
            }
            if subtract_scaled(&mut rest[at..=at + len], &divisor, guess) {
                guess -= 1;
                add_back(&mut rest[at..=at + len], &divisor);
            }
            quotient[at] = low(guess);
        }
        (Self::trimmed(quotient), Self::trimmed(rest).lowered(shift))
    }

    /// 最大公約数。
    pub fn gcd(&self, other: &Self) -> Self {
        let (mut a, mut b) = (self.clone(), other.clone());
        while let Some((_, rest)) = a.divided(&b) {
            (a, b) = (b, rest);
        }
        a
    }

    pub fn bits(&self) -> usize {
        self.0.last().map_or(0, |top| self.0.len() * 32 - top.leading_zeros() as usize)
    }

    /// 2 の `by` 乗を掛ける。
    pub fn raised(&self, by: usize) -> Self {
        let mut limbs = vec![0; by / 32];
        let mut carry = 0;
        for limb in &self.0 {
            carry |= u64::from(*limb) << (by % 32);
            limbs.push(low(carry));
            carry >>= 32;
        }
        limbs.push(low(carry));
        Self::trimmed(limbs)
    }

    /// 2 の `by` 乗で割って、端数を捨てる。
    fn lowered(&self, by: usize) -> Self {
        let limb = |i: usize| self.0.get(i).copied().map_or(0, u64::from);
        let (skip, by) = (by / 32, by % 32);
        let limbs = (skip..self.0.len()).map(|i| low((limb(i) | limb(i + 1) << 32) >> by));
        Self::trimmed(limbs.collect())
    }

    /// いちばん近い倍精度。半分なら偶数へ。
    pub fn to_f64(&self) -> f64 {
        let extra = self.bits().saturating_sub(64);
        let head = self.lowered(extra);
        let limb = |i: usize| head.0.get(i).copied().map_or(0, u64::from);
        // 落とした桁があれば、ちょうど半分とは見なさない
        let has_more = head.raised(extra) != *self;
        let head = limb(0) | limb(1) << 32 | u64::from(has_more);
        scaled(head as f64, extra as i32)
    }

    /// `self / by` にいちばん近い倍精度。
    pub fn ratio(&self, by: &Self) -> Option<f64> {
        // 商が 64 桁を超えるようにしておけば、余りは 0 かどうかだけでよい
        let extra = (by.bits() + 66).saturating_sub(self.bits());
        let (mut quotient, rest) = self.raised(extra).divided(by)?;
        // 余りがあることは、丸めるときに落とす桁に残す。桁を増やすと、大きい値が溢れる
        if let Some(lowest) = quotient.0.first_mut().filter(|_| !rest.is_zero()) {
            *lowest |= 1;
        }
        Some(scaled(quotient.to_f64(), -(extra as i32)))
    }
}

/// 2 の累乗を掛ける。途中で 0 や無限大にならないよう、2 度に分ける。
fn scaled(value: f64, exponent: i32) -> f64 {
    let half = exponent / 2;
    value * 2f64.powi(half) * 2f64.powi(exponent - half)
}

/// `divisor` の `times` 倍を引く。引きすぎたら `true`。
fn subtract_scaled(from: &mut [u32], divisor: &[u32], times: u64) -> bool {
    let (mut carry, mut borrow) = (0, false);
    for (limb, d) in from.iter_mut().zip(divisor.iter().copied().chain([0])) {
        carry += u64::from(d) * times;
        let (rest, first) = limb.overflowing_sub(low(carry));
        let (rest, second) = rest.overflowing_sub(borrow.into());
        *limb = rest;
        borrow = first || second;
        carry >>= 32;
    }
    borrow
}

fn add_back(to: &mut [u32], divisor: &[u32]) {
    let mut carry = 0;
    for (limb, d) in to.iter_mut().zip(divisor.iter().copied().chain([0])) {
        carry += u64::from(*limb) + u64::from(d);
        *limb = low(carry);
        carry >>= 32;
    }
}

impl Ord for Natural {
    fn cmp(&self, other: &Self) -> Ordering {
        let by_length = self.0.len().cmp(&other.0.len());
        by_length.then_with(|| self.0.iter().rev().cmp(other.0.iter().rev()))
    }
}

impl PartialOrd for Natural {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Natural {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut rest = self.clone();
        let mut chunks = Vec::new();
        while !rest.is_zero() {
            chunks.push(rest.divide(CHUNK_VALUE));
        }
        let mut digits = chunks.pop().unwrap_or(0).to_string();
        chunks.iter().rev().for_each(|chunk| digits.push_str(&format!("{chunk:0CHUNK$}")));
        f.pad_integral(true, "", &digits)
    }
}

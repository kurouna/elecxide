//! 1 つの行を、ほかの多くの行と比べるための控え。
//!
//! どこが違うかは要らず、共通して並ぶ文字の数だけが要るときは、表の 1 行をビットの並びで持てば、64 文字ずつ
//! まとめて求められる (H. Hyyrö, "Bit-Parallel LCS-length Computation Revisited", 2004)。似ていない行でも遅くならない。
//! 同じ所に来るビットは「その文字までで、共通する数が増えない」を表す。

use std::collections::HashMap;

const WORD: usize = u64::BITS as usize;

pub struct Pattern {
    /// 文字の位置を持つのに要る `u64` の数。
    words: usize,
    /// 文字の種類。0 は、この行に無い文字。
    ascii: [u32; 128],
    others: HashMap<char, u32>,
    /// 種類ごとに `words` 個ずつ。その文字がある所のビットが立つ。
    places: Vec<u64>,
    row: Vec<u64>,
}

impl Pattern {
    pub fn new(line: &str) -> Self {
        let words = line.chars().count().div_ceil(WORD);
        let mut pattern = Self {
            words,
            ascii: [0; 128],
            others: HashMap::new(),
            places: vec![0; words],
            row: vec![0; words],
        };
        for (at, c) in line.chars().enumerate() {
            let kind = match pattern.ascii.get_mut(c as usize) {
                Some(kind) => kind,
                None => pattern.others.entry(c).or_default(),
            };
            if *kind == 0 {
                *kind = (pattern.places.len() / words) as u32;
                pattern.places.resize(pattern.places.len() + words, 0);
            }
            pattern.places[*kind as usize * words + at / WORD] |= 1 << (at % WORD);
        }
        pattern
    }

    /// 順番を変えずに対応させられる文字の数。
    pub fn common(&mut self, other: &str) -> usize {
        self.row.fill(u64::MAX);
        for c in other.chars() {
            let kind = match self.ascii.get(c as usize) {
                Some(&kind) => kind,
                None => self.others.get(&c).copied().unwrap_or(0),
            };
            if kind == 0 {
                continue;
            }
            let places = &self.places[kind as usize * self.words..][..self.words];
            let mut carry = false;
            for (row, places) in self.row.iter_mut().zip(places) {
                let (sum, over) = row.overflowing_add(*row & places);
                let (sum, more) = sum.overflowing_add(carry.into());
                carry = over | more;
                *row = sum | (*row & !places);
            }
        }
        // 行の終わりより後ろのビットは、立ったまま変わらない
        self.row.iter().map(|row| row.count_zeros() as usize).sum()
    }
}

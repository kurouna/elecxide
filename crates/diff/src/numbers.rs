//! 比べるのに時間の掛かるものを、小さな番号に置き換える。
//!
//! 番号と位置は 32 ビットで持つ (並びの長さは、探す側の都合で 2^31 より短い)。相手に無いものは、必ず違う所になる。
//! 先に除けば、残りの書き換えが減って速くなり、答えは変わらない。

use std::collections::HashMap;
use std::hash::{BuildHasher, Hash, Hasher, RandomState};

use crate::effort::{Effort, Stopped};
use crate::myers::{self, same_head, same_tail};
use crate::{Run, anchors};

/// 相手にもあるものの番号と、元の並びでの位置。
#[derive(Default)]
struct Kept {
    numbers: Vec<u32>,
    places: Vec<u32>,
}

impl Kept {
    fn push(&mut self, number: u32, place: usize) {
        self.numbers.push(number);
        self.places.push(place as u32);
    }
}

/// 同じ所を、順不同で。
pub(crate) fn matches<T: Copy + Hash + Eq>(
    old: &[T],
    new: &[T],
    effort: Effort<'_>,
) -> Result<Vec<Run>, Stopped> {
    // 前と後ろの同じ所には、番号を付けない
    let head = same_head(old, new);
    let (a, b) = (&old[head..], &new[head..]);
    let tail = same_tail(a, b);
    let (a, b) = (&a[..a.len() - tail], &b[..b.len() - tail]);
    let mut runs =
        vec![Run { old: 0, new: 0, len: head }, Run { old: head + a.len(), new: head + b.len(), len: tail }];
    let [a, b] = numbered(a, b);
    effort.go_on()?;
    let steps = effort.hopeful_steps(a.numbers.len() + b.numbers.len());
    let same = match myers::matches_within(&a.numbers, &b.numbers, effort, steps)? {
        Some(same) => same,
        None => anchors::matches(&a.numbers, &b.numbers, effort)?,
    };
    for run in same {
        let places = a.places[run.old..][..run.len].iter().zip(&b.places[run.new..][..run.len]);
        for (i, (&old, &new)) in places.enumerate() {
            let (old, new) = (head + old as usize, head + new as usize);
            // 除いたものが間に無ければ、続いた 1 つにする
            match runs
                .last_mut()
                .filter(|last| i > 0 && (last.old + last.len, last.new + last.len) == (old, new))
            {
                Some(last) => last.len += 1,
                None => runs.push(Run { old, new, len: 1 }),
            }
        }
    }
    Ok(runs)
}

fn numbered<T: Copy + Hash + Eq>(old: &[T], new: &[T]) -> [Kept; 2] {
    let mut numbers = HashMap::with_capacity_and_hasher(old.len(), Seed::new());
    let old: Vec<u32> = old
        .iter()
        .map(|&item| {
            let next = numbers.len() as u32;
            *numbers.entry(item).or_insert(next)
        })
        .collect();
    let mut is_shared = vec![false; numbers.len()];
    let mut kept = [Kept::default(), Kept::default()];
    for (place, &item) in new.iter().enumerate() {
        if let Some(&number) = numbers.get(&item) {
            is_shared[number as usize] = true;
            kept[1].push(number, place);
        }
    }
    drop(numbers);
    let shared = old.into_iter().enumerate().filter(|(_, number)| is_shared[*number as usize]);
    shared.for_each(|(place, number)| kept[0].push(number, place));
    kept
}

/// 標準のものより速いハッシュ。種を毎回変えるので、わざと衝突させたファイルでも遅くならない。
struct Seed(u64);

impl Seed {
    fn new() -> Self {
        Self(RandomState::new().hash_one(0))
    }
}

impl BuildHasher for Seed {
    type Hasher = Folding;

    fn build_hasher(&self) -> Folding {
        Folding(self.0)
    }
}

/// 8 バイトずつ掛け、積の上と下を混ぜる。
struct Folding(u64);

impl Folding {
    /// 円周率の小数部。偏りの無い奇数なら何でもよい。
    const FACTOR: u64 = 0x243f_6a88_85a3_08d3;

    fn fold(&mut self, word: u64) {
        let product = u128::from(self.0 ^ word) * u128::from(Self::FACTOR);
        self.0 = product as u64 ^ (product >> 64) as u64;
    }
}

impl Hasher for Folding {
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        words.iter().for_each(|word| self.fold(u64::from_le_bytes(*word)));
        // 半端は、終わりの 8 バイトを重ねて読めば、写さずに済む
        let last = bytes.last_chunk().copied().unwrap_or_else(|| {
            let mut short = [0; 8];
            short[..rest.len()].copy_from_slice(rest);
            short
        });
        self.fold(u64::from_le_bytes(last));
        self.fold(bytes.len() as u64);
    }

    /// 文字列の終わりごとに呼ばれるので、混ぜるだけにする。
    fn write_u8(&mut self, byte: u8) {
        self.0 = self.0.rotate_left(8) ^ u64::from(byte);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

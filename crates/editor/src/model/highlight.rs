//! 届いた色。次が届くまでは、編集に合わせてずらして使う。

use std::ops::Range;

use text::{Bias, ChangeLog};

use style::Face;

#[derive(Clone, Debug, Default)]
pub(crate) struct Highlights {
    seq: u64,
    /// 始まりの順。
    spans: Vec<(Range<usize>, Face)>,
    /// 同じ番号までの色の、いちばん後ろの終わり。見える所の色を 2 分探索で引くため。
    reach: Vec<usize>,
}

impl Highlights {
    pub fn new(seq: u64, mut spans: Vec<(Range<usize>, Face)>) -> Self {
        spans.sort_by_key(|(r, _)| (r.start, std::cmp::Reverse(r.end)));
        let mut new = Self { seq, spans, reach: Vec::new() };
        new.measure();
        new
    }

    /// 新しい色の分だけ、終わりを求める。
    fn measure(&mut self) {
        let mut far = self.reach.last().copied().unwrap_or(0);
        self.reach.extend(self.spans[self.reach.len()..].iter().map(|(r, _)| {
            far = far.max(r.end);
            far
        }));
    }

    /// 本文の終わりに足した `at` から後の色を足し、版を `seq` にする。前の終わりまで続く色は延ばさない。
    pub fn extend(&mut self, seq: u64, at: usize, spans: Vec<(Range<usize>, Face)>) {
        self.seq = seq;
        self.spans.extend(spans.into_iter().map(|(r, face)| (at + r.start..at + r.end, face)));
        self.measure();
    }

    /// 本文の今の版に合わせる。古すぎれば捨てる。
    pub fn catch_up(&mut self, log: &ChangeLog) {
        if self.seq == log.seq() {
            return;
        }
        match log.since(self.seq) {
            Some(patches) => {
                for patch in patches {
                    for (range, _) in &mut self.spans {
                        // 語の終わりに続けて打った文字は、その語の色にする
                        let start = patch.shift(range.start, Bias::After);
                        *range = start..patch.shift(range.end, Bias::After).max(start);
                    }
                }
                self.spans.retain(|(r, _)| !r.is_empty());
            }
            None => self.spans.clear(),
        }
        self.seq = log.seq();
        self.reach.clear();
        self.measure();
    }

    /// `range` にかかる色。
    pub fn within(&self, range: Range<usize>) -> impl Iterator<Item = &(Range<usize>, Face)> {
        let end = self.spans.partition_point(|(r, _)| r.start < range.end);
        let start = self.reach.partition_point(|reach| *reach <= range.start).min(end);
        self.spans[start..end].iter().filter(move |(r, _)| r.end > range.start)
    }
}

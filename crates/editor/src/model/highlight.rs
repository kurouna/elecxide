//! 届いた色。次が届くまでは、編集に合わせてずらして使う。

use std::ops::Range;

use text::{Bias, ChangeLog};

use crate::display::face::Face;

#[derive(Debug, Default)]
pub(crate) struct Highlights {
    seq: u64,
    spans: Vec<(Range<usize>, Face)>,
}

impl Highlights {
    pub fn new(seq: u64, mut spans: Vec<(Range<usize>, Face)>) -> Self {
        spans.sort_by_key(|(r, _)| (r.start, std::cmp::Reverse(r.end)));
        Self { seq, spans }
    }

    /// 本文の終わりに足した `at` から後の色を足し、版を `seq` にする。前の終わりまで続く色は延ばさない。
    pub fn extend(&mut self, seq: u64, at: usize, spans: Vec<(Range<usize>, Face)>) {
        self.seq = seq;
        self.spans.extend(spans.into_iter().map(|(r, face)| (at + r.start..at + r.end, face)));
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
    }

    /// `range` にかかる色。
    pub fn within(&self, range: Range<usize>) -> impl Iterator<Item = &(Range<usize>, Face)> {
        let end = self.spans.partition_point(|(r, _)| r.start < range.end);
        self.spans[..end].iter().filter(move |(r, _)| r.end > range.start)
    }
}

//! 行に付けた印。本文に付いて動く。

use std::ops::Range;

use style::Face;
use text::{Bias, ChangeLog};

use crate::model::marks::highlight::Highlights;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LineMark {
    /// 行の端から端までの色。
    pub tint: Face,
    /// 行番号の横に出す字と、その色。
    pub sign: (char, Face),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct LineMarks {
    seq: u64,
    /// 最初の行の頭から、最後の行の頭まで。前から順で、重ならない。
    lines: Vec<(Range<usize>, LineMark)>,
    /// 行の中の色。
    spans: Highlights,
}

impl LineMarks {
    pub fn new(seq: u64, lines: Vec<(Range<usize>, LineMark)>, spans: Vec<(Range<usize>, Face)>) -> Self {
        Self { seq, lines, spans: Highlights::new(seq, spans) }
    }

    /// 本文の今の版に合わせる。古すぎれば捨てる。
    pub fn catch_up(&mut self, log: &ChangeLog) {
        if self.seq == log.seq() {
            return;
        }
        match log.since(self.seq) {
            Some(patches) => {
                for patch in patches {
                    for (range, _) in &mut self.lines {
                        *range = patch.shift(range.start, Bias::Before)..patch.shift(range.end, Bias::Before);
                    }
                }
            }
            None => self.lines.clear(),
        }
        self.spans.catch_up(log);
        self.seq = log.seq();
    }

    /// 頭が `start` にある行の印。
    pub fn at(&self, start: usize) -> Option<LineMark> {
        let next = self.lines.partition_point(|(range, _)| range.start <= start);
        let (range, mark) = self.lines.get(next.checked_sub(1)?)?;
        (range.end >= start).then_some(*mark)
    }

    pub fn within(&self, range: Range<usize>) -> impl Iterator<Item = &(Range<usize>, Face)> {
        self.spans.within(range)
    }
}

//! 本文に付いて動く位置。コマンドをまたいで位置を覚えるものは、数値ではなくこれを持つ。
//!
//! 持ち主が捨てれば追跡も終わるので、外す操作は要らない。

pub(crate) mod added;
pub(crate) mod blocks;
pub(crate) mod found;
pub(crate) mod highlight;
pub(crate) mod line_marks;

use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Weak};

use text::Bias;

#[derive(Clone, Debug)]
pub(crate) struct Marker(Arc<AtomicUsize>);

/// 今の位置で比べる。
impl PartialEq for Marker {
    fn eq(&self, other: &Self) -> bool {
        self.at() == other.at()
    }
}

impl Marker {
    pub fn at(&self) -> usize {
        self.0.load(Relaxed)
    }
}

/// 本文に付いて動く範囲。両端ちょうどに入った文字は含めない。
#[derive(Clone, Debug)]
pub(crate) struct Span {
    start: Marker,
    end: Marker,
}

impl Span {
    pub fn range(&self) -> Range<usize> {
        let start = self.start.at();
        start..self.end.at().max(start)
    }
}

/// バッファが動かしている印。
#[derive(Debug, Default)]
pub(crate) struct Markers(Vec<(Weak<AtomicUsize>, Bias)>);

impl Markers {
    pub fn marker(&mut self, at: usize, bias: Bias) -> Marker {
        let at = Arc::new(AtomicUsize::new(at));
        self.make_room();
        self.0.push((Arc::downgrade(&at), bias));
        Marker(at)
    }

    /// 広げる前に、持ち主の捨てたものを片付ける。編集しない本文でも、探すたびに増え続けない。
    fn make_room(&mut self) {
        if self.0.len() == self.0.capacity() {
            self.0.retain(|(at, _)| at.strong_count() > 0);
            // 残った数と同じだけ空けるので、片付ける手間は、足した数に比例する
            self.0.reserve(self.0.len() + 1);
        }
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn span(&mut self, range: Range<usize>) -> Span {
        // 空の範囲は広がらないよう、両端をそろえて動かす
        let end = if range.is_empty() { Bias::After } else { Bias::Before };
        Span { start: self.marker(range.start, Bias::After), end: self.marker(range.end, end) }
    }

    pub fn follow(&mut self, shift: impl Fn(usize, Bias) -> usize) {
        self.0.retain(|(at, bias)| {
            let Some(at) = at.upgrade() else { return false };
            at.store(shift(at.load(Relaxed), *bias), Relaxed);
            true
        });
    }
}

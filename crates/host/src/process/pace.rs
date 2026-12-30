//! 届いたものを編集器に渡す間合い。

use std::time::Instant;

use constants::process::{BATCH, BATCH_BYTES};

use super::Chunk;

/// 渡すまでの量が多いと、続きを読まずに子を待たせる。だから、溜まり続けることが無い。
#[derive(Default)]
pub(super) struct Pace {
    /// 続きを読まないでいる分。
    held: Vec<Chunk>,
    size: usize,
    last: Option<Instant>,
}

impl Pace {
    /// 次に渡す時。前に渡してから間があれば、すぐ。
    ///
    /// 渡すものがまだ無くても、待たせている分があれば、`sent` を呼んで続きを読ませる。長い 1 行の途中では、そうなる。
    pub fn due(&self, has_news: bool) -> Option<Instant> {
        (has_news || !self.held.is_empty()).then(|| self.last.map_or_else(Instant::now, |last| last + BATCH))
    }

    /// 読み終えた。
    pub fn took(&mut self, chunk: Chunk) {
        self.size += chunk.len;
        if self.size < BATCH_BYTES { chunk.done() } else { self.held.push(chunk) }
    }

    /// 編集器に渡した。
    pub fn sent(&mut self) {
        self.held.drain(..).for_each(Chunk::done);
        (self.size, self.last) = (0, Some(Instant::now()));
    }
}

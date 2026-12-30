//! 届いたものを編集器に渡す間合い。

use std::time::Instant;

use constants::process::{BATCH, BATCH_BYTES};

use super::{Chunk, Tail};

/// 渡すまでの量が多いと、続きを読まずに子を待たせる。だから、溜まり続けることが無い。
#[derive(Default)]
pub(super) struct Pace {
    /// 続きを読まないでいる分。
    held: Vec<Chunk>,
    size: usize,
    last: Option<Instant>,
}

impl Pace {
    /// 渡す時が来ていれば、`give` で渡して続きを読ませる。来ていなければ、その時を返す。
    ///
    /// 渡すものがまだ無くても、待たせている分があれば、時が来たら続きを読ませる。長い 1 行の途中では、そうなる。
    /// 子が終わった後の待ち時間 (`tail`) は、そこから数え直す。それまで、続きを読ませていなかった。
    pub fn keep(&mut self, has_news: bool, tail: Option<&mut Tail>, give: impl FnOnce()) -> Option<Instant> {
        let due = self.due(has_news)?;
        if due > Instant::now() {
            return Some(due);
        }
        if has_news {
            give();
        }
        self.held.drain(..).for_each(Chunk::done);
        (self.size, self.last) = (0, Some(Instant::now()));
        tail.into_iter().for_each(|tail| tail.took(0));
        None
    }

    /// 次に渡す時。前に渡してから間があれば、すぐ。
    fn due(&self, has_news: bool) -> Option<Instant> {
        (has_news || !self.held.is_empty()).then(|| self.last.map_or_else(Instant::now, |last| last + BATCH))
    }

    /// 読み終えた。
    pub fn took(&mut self, chunk: Chunk) {
        self.size += chunk.len;
        if self.size < BATCH_BYTES { chunk.done() } else { self.held.push(chunk) }
    }
}

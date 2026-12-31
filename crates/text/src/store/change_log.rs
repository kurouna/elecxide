//! 本文の編集の記録。読み手は「前に見た番号」を渡し、その後の編集だけを受け取る。

use std::collections::VecDeque;

use constants::text::{CHANGE_LOG_MAX_CHANGES, CHANGE_LOG_MAX_ENTRIES};

use crate::Patch;

#[derive(Clone, Debug, Default)]
pub struct ChangeLog {
    entries: VecDeque<Patch>,
    /// `entries` の先頭より前に捨てた件数。最後の編集の番号は `dropped + entries.len()`。
    dropped: u64,
    /// `entries` が持つ、置き換えた所の数の合計。
    changes: usize,
}

impl ChangeLog {
    /// 最後の編集の番号。編集ごとに 1 増える。
    pub fn seq(&self) -> u64 {
        self.dropped + self.entries.len() as u64
    }

    pub fn push(&mut self, patch: Patch) -> &Patch {
        self.changes += patch.len();
        self.entries.push_back(patch);
        &self.entries[self.entries.len() - 1]
    }

    /// 古い記録を捨てる。読み手が追い付いた後に呼べば、だれも読み損なわない。
    pub fn trim(&mut self) {
        if self.entries.len() > CHANGE_LOG_MAX_ENTRIES {
            self.forget(self.entries.len() - CHANGE_LOG_MAX_ENTRIES / 2);
        }
        while self.changes > CHANGE_LOG_MAX_CHANGES {
            self.forget(1);
        }
    }

    fn forget(&mut self, count: usize) {
        self.changes -= self.entries.drain(..count).map(|patch| patch.len()).sum::<usize>();
        self.dropped += count as u64;
    }

    /// 本文を丸ごと入れ替えた。それより前を見ていた読み手は全部を読み直す。
    pub fn reset(&mut self) {
        self.dropped = self.seq() + 1;
        self.entries.clear();
        self.changes = 0;
    }

    /// `seq` より後の編集を古い順に。もう残っていない、または未来の番号なら `None` (全部を読み直す)。
    pub fn since(&self, seq: u64) -> Option<impl Iterator<Item = &Patch>> {
        let skip = usize::try_from(seq.checked_sub(self.dropped)?).ok()?;
        (skip <= self.entries.len()).then(|| self.entries.iter().skip(skip))
    }
}

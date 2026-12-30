//! 本文の変更の記録。読み手は「前に見た番号」を渡し、その後の変更だけを受け取る。

use std::collections::VecDeque;

use constants::text::CHANGE_LOG_MAX_ENTRIES;

use crate::LineCol;

/// 1 回の置き換え。位置は、その変更を当てる直前の本文でのもの (`new_end` だけは直後)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub start: usize,
    pub old_len: usize,
    pub new_len: usize,
    pub start_at: LineCol,
    pub old_end_at: LineCol,
    pub new_end_at: LineCol,
}

impl Change {
    /// 触った行の数。改行を含まない打鍵なら、前も後も 1。
    pub fn old_lines(&self) -> usize {
        self.old_end_at.line - self.start_at.line + 1
    }

    pub fn new_lines(&self) -> usize {
        self.new_end_at.line - self.start_at.line + 1
    }

    /// 変更の前の位置を、変更の後の位置へ移す。範囲の中は置き換えた文字の末尾へ、範囲より前はそのまま。
    pub fn shift(&self, at: usize) -> usize {
        let old_end = self.start + self.old_len;
        if at < self.start {
            at
        } else if at >= old_end {
            at - self.old_len + self.new_len
        } else {
            self.start + self.new_len
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ChangeLog {
    entries: VecDeque<Change>,
    /// `entries` の先頭より前に捨てた件数。最後の変更の番号は `dropped + entries.len()`。
    dropped: u64,
}

impl ChangeLog {
    /// 最後の変更の番号。変更ごとに 1 増える。
    pub fn seq(&self) -> u64 {
        self.dropped + self.entries.len() as u64
    }

    pub fn push(&mut self, change: Change) {
        self.entries.push_back(change);
        if self.entries.len() > CHANGE_LOG_MAX_ENTRIES {
            let drop = CHANGE_LOG_MAX_ENTRIES / 2;
            self.entries.drain(..drop);
            self.dropped += drop as u64;
        }
    }

    /// 本文を丸ごと入れ替えた。それより前を見ていた読み手は全部を読み直す。
    pub fn reset(&mut self) {
        self.dropped = self.seq() + 1;
        self.entries.clear();
    }

    /// `seq` より後の変更を古い順に。もう残っていない、または未来の番号なら `None` (全部を読み直す)。
    pub fn since(&self, seq: u64) -> Option<impl Iterator<Item = &Change>> {
        let skip = usize::try_from(seq.checked_sub(self.dropped)?).ok()?;
        (skip <= self.entries.len()).then(|| self.entries.iter().skip(skip))
    }
}

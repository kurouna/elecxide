//! 1 回の編集。重ならない置き換えの並びで、位置を編集の前から後へ移せる。

use std::ops::Range;

use constants::text::{SPLICE_MAX_EDITS, SPLICE_MAX_GAP};

use crate::{LineCol, Text};

/// 1 か所の置き換え。位置はどれも、編集の前の本文でのもの。
///
/// 後ろの置き換えから順に当てると、位置をずらさずに 1 つずつ当てられる (構文木はこの形で受け取る)。
/// そのとき `new_end` は、この置き換えを当てた直後の終わりになる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub start: usize,
    pub old_end: usize,
    pub new_end: usize,
    pub start_at: LineCol,
    pub old_end_at: LineCol,
    pub new_end_at: LineCol,
}

/// 位置ちょうどに文字が入ったとき、どちらに付くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bias {
    /// 入った文字の前にとどまる。
    Before,
    /// 入った文字の後ろへ動く。
    After,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Patch {
    /// 前から順。
    changes: Vec<Change>,
    /// 同じ番号の置き換えの手前までに、本文が延びた長さ。
    growth: Vec<isize>,
}

impl Patch {
    fn push(&mut self, change: Change) {
        let growth = self.changes.last().map_or(0, |last| self.growth_after(self.changes.len() - 1, last));
        self.changes.push(change);
        self.growth.push(growth);
    }

    fn growth_after(&self, i: usize, change: &Change) -> isize {
        self.growth[i] + change.new_end as isize - change.old_end as isize
    }

    /// 後ろから順の置き換え。
    pub fn changes(&self) -> impl Iterator<Item = &Change> {
        self.changes.iter().rev()
    }

    pub fn len(&self) -> usize {
        self.changes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// 編集の前の位置を、後の位置へ移す。置き換えた範囲の中は、入れた文字の終わりへ。
    pub fn shift(&self, at: usize, bias: Bias) -> usize {
        let next = self.changes.partition_point(|c| match bias {
            Bias::Before => c.start < at,
            Bias::After => c.start <= at,
        });
        let Some(i) = next.checked_sub(1) else { return at };
        let change = &self.changes[i];
        if at < change.old_end {
            change.new_end.saturating_add_signed(self.growth[i])
        } else {
            at.saturating_add_signed(self.growth_after(i, change))
        }
    }

    /// 編集の後での範囲。中身が変わっていれば `None`。両端ちょうどに入った文字は含めない。
    pub fn shift_range(&self, range: &Range<usize>) -> Option<Range<usize>> {
        let next = self.changes.partition_point(|c| c.old_end <= range.start && c.start < range.end);
        if self.changes.get(next).is_some_and(|c| c.start < range.end) {
            return None;
        }
        let growth = next.checked_sub(1).map_or(0, |i| self.growth_after(i, &self.changes[i]));
        Some(range.start.saturating_add_signed(growth)..range.end.saturating_add_signed(growth))
    }
}

impl Text {
    /// 本文を変える。`edits` は前から順で、重ならず、文字の途中で切れないこと。
    pub fn edit<S: AsRef<str>>(&mut self, edits: &[(Range<usize>, S)]) -> Patch {
        debug_assert!(edits.windows(2).all(|w| w[0].0.end <= w[1].0.start), "sorted and disjoint");
        let mut patch = Patch::default();
        for (range, with) in edits {
            let with = with.as_ref();
            let start_at = self.line_col(range.start);
            patch.push(Change {
                start: range.start,
                old_end: range.end,
                new_end: range.start + with.len(),
                start_at,
                old_end_at: self.line_col(range.end),
                new_end_at: advance(start_at, with),
            });
        }
        self.splice(edits);
        patch
    }

    /// 多ければ、近いものどうしをつないでから入れる。木が細切れにならない。
    fn splice<S: AsRef<str>>(&mut self, edits: &[(Range<usize>, S)]) {
        if edits.len() <= SPLICE_MAX_EDITS {
            for (range, with) in edits.iter().rev() {
                self.replace(range.clone(), with.as_ref());
            }
            return;
        }
        for near in edits.chunk_by(|(a, _), (b, _)| b.start - a.end <= SPLICE_MAX_GAP).rev() {
            self.splice_near(near);
        }
    }

    fn splice_near<S: AsRef<str>>(&mut self, edits: &[(Range<usize>, S)]) {
        let (Some((first, _)), Some((last, _))) = (edits.first(), edits.last()) else { return };
        let whole = first.start..last.end;
        // 消す分は要らない。離れた 1 か所だけの組なら、入れる分だけになる
        let len: usize = edits.iter().map(|(_, with)| with.as_ref().len()).sum();
        let gaps: usize = edits.windows(2).map(|w| w[1].0.start - w[0].0.end).sum();
        let mut joined = String::with_capacity(len + gaps);
        let mut copied = whole.start;
        for (range, with) in edits {
            joined.extend(self.chunks(copied..range.start));
            joined.push_str(with.as_ref());
            copied = range.end;
        }
        self.replace(whole, &joined);
    }
}

/// `s` を入れた後の終わりの行と桁。
fn advance(at: LineCol, s: &str) -> LineCol {
    match s.rfind('\n') {
        None => LineCol { line: at.line, col: at.col + s.len() },
        Some(last) => LineCol {
            line: at.line + memchr::memchr_iter(b'\n', s.as_bytes()).count(),
            col: s.len() - last - 1,
        },
    }
}

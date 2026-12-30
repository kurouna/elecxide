//! 矩形。行の範囲と桁の範囲で表す。桁は表示幅で数え、全角の途中に掛かる端はその文字の先頭に寄せる。

use std::ops::Range;

use constants::{display::COLUMN_SCAN_BYTES, editing::MAX_REPEAT_BYTES};
use text::{Text, display_width};

use crate::{Edits, TooLarge};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rectangle {
    pub lines: Range<usize>,
    pub columns: Range<usize>,
    tab_width: usize,
}

impl Rectangle {
    /// 2 つの位置を角とする矩形。行頭から遠すぎて桁を数えられないなら `None`。
    pub fn between(text: &Text, a: usize, b: usize, tab_width: usize) -> Option<Self> {
        let (a, b) = (text.floor(a), text.floor(b));
        let (line_a, line_b) = (text.line_of(a), text.line_of(b));
        let (x, y) = (column(text, a, tab_width)?, column(text, b, tab_width)?);
        Some(Self {
            lines: line_a.min(line_b)..line_a.max(line_b) + 1,
            columns: x.min(y)..x.max(y),
            tab_width,
        })
    }

    pub fn width(&self) -> usize {
        self.columns.len()
    }

    /// 行の中で矩形に入る範囲。左の辺に届かない行は `None`。
    pub fn range_in(&self, text: &Text, line: usize) -> Option<Range<usize>> {
        let (start, reached) = text.at_column(line, self.columns.start, self.tab_width);
        let is_short = start == text.line_range(line).end && reached < self.columns.start;
        (!is_short).then(|| start..text.at_column(line, self.columns.end, self.tab_width).0.max(start))
    }

    /// 各行の中身。右の辺に届かない行は空白で埋め、左の辺にも届かない行は空にする。
    pub fn rows(&self, text: &Text) -> Result<Vec<String>, TooLarge> {
        let mut budget = Budget::default();
        let row = |line| {
            let Some(range) = self.range_in(text, line) else { return Ok(String::new()) };
            let mut row = text.slice(range).into_owned();
            let missing = self.width().saturating_sub(display_width(&row, self.tab_width));
            budget.take(row.len() + missing)?;
            row.extend(std::iter::repeat_n(' ', missing));
            Ok(row)
        };
        self.lines.clone().map(row).collect()
    }

    pub fn delete(&self, text: &Text) -> Edits {
        let ranges = self.lines.clone().filter_map(|line| self.range_in(text, line));
        ranges.filter(|r| !r.is_empty()).map(|r| (r, String::new())).collect()
    }

    /// どの行も `with` に置き換える。左の辺に届かない行は、空白を足してから入れる。
    pub fn replace(&self, text: &Text, with: &str) -> Result<Edits, TooLarge> {
        let mut budget = Budget::default();
        let edit = |line| {
            let range = self.range_in(text, line);
            let padding = if range.is_none() { self.gap(text, line, self.columns.start) } else { 0 };
            budget.take(padding + with.len())?;
            let end = text.line_range(line).end;
            Ok((range.unwrap_or(end..end), format!("{}{with}", " ".repeat(padding))))
        };
        self.lines.clone().map(edit).collect()
    }

    /// 右隣へ `count` 個並べる。中身の無い短い行は触らず、行末に空白を残さない。
    pub fn duplicate(&self, text: &Text, count: usize) -> Result<Edits, TooLarge> {
        let mut budget = Budget::default();
        let mut edits = Edits::new();
        for (line, row) in self.lines.clone().zip(self.rows(text)?) {
            let Some(range) = self.range_in(text, line).filter(|r| !r.is_empty()) else { continue };
            budget.take(row.len().saturating_mul(count))?;
            let mut copy = " ".repeat(self.gap(text, line, self.columns.end)) + &row.repeat(count);
            if range.end == text.line_range(line).end {
                copy.truncate(copy.trim_end_matches(' ').len());
            }
            edits.push((range.end..range.end, copy));
        }
        Ok(edits)
    }

    /// 行の終わりから `column` までに足りない桁。
    fn gap(&self, text: &Text, line: usize, column: usize) -> usize {
        column.saturating_sub(text.at_column(line, column, self.tab_width).1)
    }
}

/// `rows` を、`at` を左上として差し込む。届かない行は空白で、足りない行は改行で補う。
///
/// 返すのは編集と、差し込んだ後の右下の位置。
pub fn insert_rectangle(
    text: &Text,
    at: usize,
    rows: &[&str],
    tab_width: usize,
) -> Result<(Edits, usize), TooLarge> {
    let left = column(text, at, tab_width).ok_or(TooLarge)?;
    let first = text.line_of(at);
    let mut budget = Budget::default();
    let mut edits = Edits::new();
    for (line, row) in (first..).zip(rows) {
        budget.take(left + row.len())?;
        if line < text.line_count() {
            let (at, reached) = text.at_column(line, left, tab_width);
            let is_end = at == text.line_range(line).end;
            let padding = if is_end { left.saturating_sub(reached) } else { 0 };
            edits.push((at..at, format!("{}{row}", " ".repeat(padding))));
        } else {
            // 末尾より下の行は、最後の行への編集の続きにする
            let below = format!("\n{}{row}", " ".repeat(left));
            match edits.last_mut().filter(|(range, _)| range.end == text.len()) {
                Some((_, with)) => with.push_str(&below),
                None => edits.push((text.len()..text.len(), below)),
            }
        }
    }
    let inserted: usize = edits.iter().map(|(_, with)| with.len()).sum();
    let end = edits.last().map_or(at, |(range, _)| range.start + inserted);
    Ok((edits, end))
}

fn column(text: &Text, at: usize, tab_width: usize) -> Option<usize> {
    let start = text.line_range(text.line_of(at)).start;
    (at - start <= COLUMN_SCAN_BYTES).then(|| display_width(&text.slice(start..at), tab_width))
}

/// 作ってよい文字の残り。
struct Budget(usize);

impl Default for Budget {
    fn default() -> Self {
        Self(MAX_REPEAT_BYTES)
    }
}

impl Budget {
    fn take(&mut self, bytes: usize) -> Result<(), TooLarge> {
        self.0 = self.0.checked_sub(bytes).ok_or(TooLarge)?;
        Ok(())
    }
}

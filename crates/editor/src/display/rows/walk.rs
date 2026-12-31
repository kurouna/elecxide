//! 段から段へ動く。

use super::{Rows, VisualRow};
use crate::model::marks::blocks::Side;
use crate::model::marks::blocks::{Part, RowKey};

impl Rows<'_> {
    pub(super) fn first(&self) -> VisualRow {
        self.row(RowKey { line: 0, part: Part::Above(0) })
    }

    pub fn last(&self) -> VisualRow {
        self.row(RowKey { line: self.text.line_count() - 1, part: Part::Below(usize::MAX) })
    }

    pub fn next(&self, row: &VisualRow) -> Option<VisualRow> {
        let line = row.key.line;
        let part = match (row.key.part, row.next) {
            (Part::Above(n), _) => Part::Above(n + 1),
            (Part::Text(_), Some(next)) => Part::Text(next),
            (Part::Text(_), None) => Part::Below(0),
            (Part::Below(n), _) => Part::Below(n + 1),
        };
        if let Part::Below(n) = part
            && n >= self.blocks.count(line, Side::Below)
        {
            return (line + 1 < self.text.line_count())
                .then(|| self.row(RowKey { line: line + 1, part: Part::Above(0) }));
        }
        Some(self.row(RowKey { line, part }))
    }

    fn previous(&self, row: &VisualRow) -> Option<VisualRow> {
        let line = row.key.line;
        if let Some((turn, _)) = row.turn.filter(|(turn, _)| *turn > 0) {
            let joined = self.line(line);
            return Some(self.table_row(line, &self.folds(line, &joined)?, turn - 1, joined.len()));
        }
        let part = match row.key.part {
            Part::Below(0) => Part::Text(usize::MAX),
            Part::Below(n) => Part::Below(n - 1),
            Part::Text(at) if at > 0 => Part::Text(self.line(line).floor(at - 1)),
            Part::Text(_) if self.blocks.count(line, Side::Above) > 0 => {
                Part::Above(self.blocks.count(line, Side::Above) - 1)
            }
            Part::Above(n) if n > 0 => Part::Above(n - 1),
            Part::Text(_) | Part::Above(_) => {
                let line = line.checked_sub(1)?;
                return Some(self.row(RowKey { line, part: Part::Below(usize::MAX) }));
            }
        };
        Some(self.row(RowKey { line, part }))
    }

    /// `n` 段だけ動く (負なら上へ)。返すのは、端で止まるまでに動けた数。
    pub fn walk(&self, from: &VisualRow, n: i64) -> (VisualRow, i64) {
        if !self.is_wrapping() {
            let from = self.blocks.index(from.key);
            let last = self.text.line_count() + self.blocks.len() - 1;
            let to = from.saturating_add_signed(n as isize).min(last);
            return (self.row(self.blocks.key(to)), to as i64 - from as i64);
        }
        self.follow(from, n, |_| true)
    }

    /// `n` 段だけ動く。足した段は飛ばして数えない。
    pub fn walk_text(&self, from: &VisualRow, n: i64) -> (VisualRow, i64) {
        if !self.is_wrapping() {
            let line = from.line().saturating_add_signed(n as isize).min(self.text.line_count() - 1);
            return (self.text_row(line, 0), line as i64 - from.line() as i64);
        }
        self.follow(from, n, VisualRow::is_text)
    }

    fn follow(&self, from: &VisualRow, n: i64, counts: fn(&VisualRow) -> bool) -> (VisualRow, i64) {
        let mut at = from.clone();
        let mut row = from.clone();
        let mut moved = 0;
        while moved < n.abs() {
            match if n > 0 { self.next(&at) } else { self.previous(&at) } {
                Some(next) => at = next,
                None => break,
            }
            if counts(&at) {
                row = at.clone();
                moved += 1;
            }
        }
        (row, moved * n.signum())
    }

    /// `from` から `to` まで下る段の数。`limit` を超えるか、`to` が上にあれば `None`。
    pub fn distance(&self, from: &VisualRow, to: &VisualRow, limit: usize) -> Option<usize> {
        if !self.is_wrapping() {
            let distance = self.blocks.index(to.key).checked_sub(self.blocks.index(from.key));
            return distance.filter(|n| *n <= limit);
        }
        let mut row = from.clone();
        for n in 0..=limit {
            if row.key >= to.key {
                return (row.key == to.key).then_some(n);
            }
            row = self.next(&row)?;
        }
        None
    }

    /// カーソルの段より下に、行の絵か、打っている途中の文字が続く段の数。
    pub fn tail(&self, cursor: usize) -> usize {
        let number = self.text.line_of(cursor);
        if let Some(picture) = self.picture(number) {
            return picture.rows - 1;
        }
        let line = self.line(number);
        let Some(inline) = line.inlines.iter().find(|i| i.at == cursor && i.caret.is_some()) else {
            return 0;
        };
        let end = line.floor(line.before(cursor) + inline.text.len() - 1);
        let last = self.text_row(number, end);
        self.distance(&self.row_at(cursor), &last, self.screen.rows as usize).unwrap_or(0)
    }

    /// 最後の段から `n` 段上。無ければ `None`。`n` は 1 画面分まで。
    pub(super) fn above_last(&self, n: usize) -> Option<VisualRow> {
        if !self.is_wrapping() {
            let (row, moved) = self.walk(&self.last(), -(n as i64));
            return (moved == -(n as i64)).then_some(row);
        }
        let tail = self.tail.get_or_init(|| {
            let above = |row: &VisualRow| self.previous(row);
            std::iter::successors(Some(self.last()), above).take(self.screen.rows as usize + 1).collect()
        });
        tail.get(n).cloned()
    }
}

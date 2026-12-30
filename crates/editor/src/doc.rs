//! バッファとビューを組にした編集の窓口。カーソル・マーク・履歴をここでそろえて動かす。

use std::ops::Range;

use text::{Text, normalize_newlines};

use crate::buffer::Buffer;
use crate::undo::{EditKind, Op};
use crate::view::View;

pub struct Doc<'a> {
    pub buffer: &'a mut Buffer,
    pub view: &'a mut View,
}

impl Doc<'_> {
    pub fn text(&self) -> &Text {
        self.buffer.text()
    }

    pub fn len(&self) -> usize {
        self.text().len()
    }

    pub fn is_empty(&self) -> bool {
        self.text().is_empty()
    }

    pub fn cursor(&self) -> usize {
        self.view.cursor
    }

    pub fn set_cursor(&mut self, at: usize) {
        self.view.cursor = self.text().floor(at);
    }

    /// カーソルのある行 (改行を含まない範囲)。
    pub fn cursor_line(&self) -> Range<usize> {
        self.text().line_range(self.text().line_of(self.cursor()))
    }

    // --- 編集 ---

    /// 範囲を置き換える。カーソルは編集に合わせて動く。入れたバイト数を返す。
    pub fn replace(&mut self, range: Range<usize>, with: &str, kind: EditKind) -> usize {
        self.edit(range, with, kind, None)
    }

    /// 範囲を置き換え、カーソルを `cursor` (置き換えた後の位置) に置く。redo でもそこへ戻る。
    pub fn replace_to(&mut self, range: Range<usize>, with: &str, kind: EditKind, cursor: usize) -> usize {
        self.edit(range, with, kind, Some(cursor))
    }

    /// 1 文字なら続けて打つとまとまり、2 文字以上なら独立した 1 回になる。
    pub fn insert(&mut self, at: usize, with: &str) -> usize {
        let kind = if with.chars().nth(1).is_some() { EditKind::Paste } else { EditKind::Insert };
        self.replace(at..at, with, kind)
    }

    pub fn delete(&mut self, range: Range<usize>) {
        self.replace(range, "", EditKind::Delete);
    }

    fn edit(&mut self, range: Range<usize>, with: &str, kind: EditKind, explicit: Option<usize>) -> usize {
        if self.buffer.read_only {
            return 0;
        }
        let normalized;
        let with = if with.contains('\r') {
            normalized = normalize_newlines(with.to_owned());
            &normalized
        } else {
            with
        };
        let range = self.text().clip(range);
        self.view.mark_active = false;
        let before = self.text().floor(self.view.cursor);
        if range.is_empty() && with.is_empty() {
            self.set_cursor(explicit.unwrap_or(before));
            return 0;
        }
        let removed = self.text().slice(range.clone()).into_owned();
        let change = self.buffer.apply(range.clone(), with);
        let after = change.shift(before);
        self.set_cursor(explicit.unwrap_or(after));
        self.view.follow_own(&change, self.buffer.log().seq());
        let op = Op { at: range.start, removed, inserted: with.to_owned(), before, after };
        self.buffer.history.record(kind, op, explicit.map(|_| self.view.cursor));
        with.len()
    }

    /// 中の編集をまとめて 1 回の undo にする。入れ子にしてもよく、いちばん外側で閉じる。
    pub fn transaction<R>(&mut self, body: impl FnOnce(&mut Self) -> R) -> R {
        self.buffer.history.begin();
        let result = body(self);
        self.buffer.history.commit(self.view.cursor);
        result
    }

    /// 続けて打っても、ここから先を別の 1 回にする。
    pub fn break_undo(&mut self) {
        self.buffer.history.finish_group();
    }

    /// 1 回分を戻す。戻すものが無い、読み取り専用、トランザクションの途中なら `false`。
    pub fn undo(&mut self) -> bool {
        if self.buffer.read_only {
            return false;
        }
        let Some(group) = self.buffer.history.pop_undo() else { return false };
        let ops: Vec<_> =
            group.ops.iter().rev().map(|o| (o.at, o.inserted.len(), o.removed.clone())).collect();
        let cursor = group.ops.first().map_or(0, |o| o.before);
        self.replay(ops, cursor)
    }

    pub fn redo(&mut self) -> bool {
        if self.buffer.read_only {
            return false;
        }
        let Some(group) = self.buffer.history.pop_redo() else { return false };
        let ops: Vec<_> = group.ops.iter().map(|o| (o.at, o.removed.len(), o.inserted.clone())).collect();
        let cursor = group.after.or(group.ops.last().map(|o| o.after)).unwrap_or(0);
        self.replay(ops, cursor)
    }

    fn replay(&mut self, ops: Vec<(usize, usize, String)>, cursor: usize) -> bool {
        for (at, len, with) in ops {
            let change = self.buffer.apply(at..at + len, &with);
            self.view.follow_own(&change, self.buffer.log().seq());
        }
        self.set_cursor(cursor);
        true
    }

    // --- マーク ---

    /// 今のマークをリングへ送り、カーソルの位置に置く。選択はしない。
    pub fn push_mark(&mut self) {
        self.view.push_mark(self.view.cursor);
    }

    pub fn set_mark(&mut self, at: usize) {
        self.view.push_mark(self.buffer.text().floor(at));
        self.view.mark_active = true;
    }

    pub fn clear_mark(&mut self) {
        self.view.mark_active = false;
    }

    /// リングの新しいマークへ戻る。リングが空なら今のマークへ。どちらも無ければ `false`。
    pub fn pop_mark(&mut self) -> bool {
        let Some(at) = self.view.mark_ring.pop().or(self.view.mark) else { return false };
        self.set_cursor(at);
        self.view.mark = Some(self.view.cursor);
        self.view.mark_active = false;
        true
    }

    pub fn region(&self) -> Option<Range<usize>> {
        self.view.region(self.text())
    }

    /// 空でない選択範囲。
    pub fn selection(&self) -> Option<Range<usize>> {
        self.region().filter(|r| !r.is_empty())
    }
}

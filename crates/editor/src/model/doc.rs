//! バッファとビューを組にした編集の窓口。カーソル・マーク・履歴をここでそろえて動かす。

use std::borrow::Cow;
use std::ops::Range;

use text::{Bias, Text, normalize_newlines};

use crate::model::buffer::Buffer;
use crate::model::marks::Span;
use crate::model::undo::{EditKind, Op};
use crate::model::view::{Shape, View};

/// 編集の後のカーソル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Point {
    /// 編集に付いて動く。カーソルちょうどに入った文字の前に残る。
    Before,
    /// 編集に付いて動く。カーソルちょうどに入った文字の後ろへ動く。
    After,
    /// 編集の後のこの位置。
    At(usize),
}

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
        // ビューが知らない編集が残っていると、後で `at` がもう一度ずれる
        self.view.catch_up(self.buffer);
        self.view.cursor = self.text().floor(at);
    }

    /// カーソルのある行 (改行を含まない範囲)。
    pub fn cursor_line(&self) -> Range<usize> {
        self.text().line_range(self.text().line_of(self.cursor()))
    }

    // --- 編集 ---

    /// 範囲を置き換える。カーソルは編集に合わせて動く。
    pub fn replace(&mut self, range: Range<usize>, with: &str, kind: EditKind) {
        self.edit(&[(range, with)], kind, Point::After);
    }

    /// 範囲を置き換え、カーソルを `cursor` (置き換えた後の位置) に置く。redo でもそこへ戻る。
    pub fn replace_to(&mut self, range: Range<usize>, with: &str, kind: EditKind, cursor: usize) {
        self.edit(&[(range, with)], kind, Point::At(cursor));
    }

    /// 範囲を置き換え、入れた文字に付いて動く範囲を返す。
    pub(crate) fn replace_span(&mut self, range: Range<usize>, with: &str, cursor: usize) -> Span {
        let start = range.start;
        // 入れるときに改行をそろえるので、範囲もその長さで数える
        let with = &*normalized(with);
        self.replace_to(range, with, EditKind::Paste, cursor);
        self.buffer.span(start..start + with.len())
    }

    /// 文字を差し込み、入れた文字に付いて動く範囲を返す。`edits` は消す範囲を持たないこと。
    pub(crate) fn insert_spans(&mut self, edits: &[(Range<usize>, String)], cursor: usize) -> Vec<Span> {
        let edits: Vec<_> = edits.iter().map(|(at, with)| (at.clone(), normalized(with))).collect();
        self.edit(&edits, EditKind::Paste, Point::At(cursor));
        let mut grown = 0;
        let place = |(at, with): &(Range<usize>, Cow<'_, str>)| {
            let start = at.start + grown;
            grown += with.len();
            self.buffer.span(start..start + with.len())
        };
        edits.iter().map(place).collect()
    }

    /// 1 文字なら続けて打つとまとまり、2 文字以上なら独立した 1 回になる。
    pub fn insert(&mut self, at: usize, with: &str) {
        let kind = if with.chars().nth(1).is_some() { EditKind::Paste } else { EditKind::Insert };
        self.replace(at..at, with, kind);
    }

    pub fn delete(&mut self, range: Range<usize>) {
        self.replace(range, "", EditKind::Delete);
    }

    /// 離れた所を一度に変える。`edits` は前から順で、重ならないこと。
    ///
    /// 広い範囲を丸ごと入れ替えると、ほかのペインやマークの位置が分からなくなる。変わる所だけを渡す。
    pub fn edit<S: AsRef<str>>(&mut self, edits: &[(Range<usize>, S)], kind: EditKind, point: Point) {
        if self.buffer.read_only {
            return;
        }
        self.view.selecting = None;
        let edits: Vec<_> = edits
            .iter()
            .map(|(range, with)| (self.text().clip(range.clone()), normalized(with.as_ref())))
            .filter(|(range, with)| !is_same(self.text(), range, with))
            .collect();
        let before = self.text().floor(self.view.cursor);
        if edits.is_empty() {
            return self.set_cursor(if let Point::At(at) = point { at } else { before });
        }
        if !self.buffer.permits(&edits) {
            return;
        }
        let mut op = Op::new(self.text(), &edits, before);
        let after = self.apply(&edits, point);
        self.set_cursor(after);
        op.after = self.view.cursor;
        self.buffer.history.record(kind, op);
    }

    /// 今の編集は断られていない。
    pub(crate) fn accepted(&self) -> bool {
        !self.buffer.read_only && !self.buffer.is_refused()
    }

    /// 選択を残したまま、行の形だけを変える。
    pub(crate) fn edit_selected<S: AsRef<str>>(
        &mut self,
        edits: &[(Range<usize>, S)],
        kind: EditKind,
        point: Point,
    ) {
        let selecting = self.view.selecting;
        self.edit(edits, kind, point);
        self.view.selecting = selecting;
    }

    /// 本文を変え、ビューを付いて行かせる。カーソルの新しい位置を返す。
    fn apply<S: AsRef<str>>(&mut self, edits: &[(Range<usize>, S)], point: Point) -> usize {
        self.view.catch_up(self.buffer);
        let seq = self.buffer.log().seq() + 1;
        let patch = self.buffer.apply(edits);
        let cursor = match point {
            Point::At(at) => at,
            Point::Before => patch.shift(self.view.cursor, Bias::Before),
            Point::After => patch.shift(self.view.cursor, Bias::After),
        };
        self.view.follow_own(patch, seq);
        cursor
    }

    /// 中の編集をまとめて 1 回の undo にする。入れ子にしてもよく、いちばん外側で閉じる。
    pub fn transaction<R>(&mut self, body: impl FnOnce(&mut Self) -> R) -> R {
        self.buffer.history.begin();
        let result = body(self);
        self.buffer.history.commit(self.view.cursor);
        result
    }

    /// `transaction` と同じで、うまくいかなければ、中の編集を無かったことにする。
    pub fn attempt<R, E>(&mut self, body: impl FnOnce(&mut Self) -> Result<R, E>) -> Result<R, E> {
        let before = self.buffer.history.next_id();
        let result = self.transaction(body);
        if result.is_err() && self.buffer.history.next_id() != before {
            self.take_back();
        }
        result
    }

    /// 最後の 1 回を、無かったことにする。`undo` と違い、やり直しでも戻らない。
    pub(crate) fn take_back(&mut self) {
        if self.undo() {
            self.buffer.history.forget_undone();
        }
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
        let Some(group) = self.buffer.history.pop_undo().cloned() else { return false };
        for op in group.ops.iter().rev() {
            self.apply(&op.undo(), Point::Before);
        }
        self.set_cursor(group.before());
        true
    }

    pub fn redo(&mut self) -> bool {
        if self.buffer.read_only {
            return false;
        }
        let Some(group) = self.buffer.history.pop_redo().cloned() else { return false };
        for op in &group.ops {
            self.apply(&op.redo(), Point::Before);
        }
        self.set_cursor(group.after());
        true
    }

    /// 履歴のその時点まで、続けて戻すかやり直す。履歴に無ければ何もせず `false`。
    pub fn go_to(&mut self, moment: u64) -> bool {
        let Some(steps) = self.buffer.history.steps_to(moment) else { return false };
        (0..steps.abs()).all(|_| if steps > 0 { self.undo() } else { self.redo() })
    }

    // --- マーク ---

    /// 今のマークをリングへ送り、カーソルの位置に置く。選択はしない。
    pub fn push_mark(&mut self) {
        self.view.push_mark(self.view.cursor);
    }

    /// 飛ぶ前に、元の位置をマークに残す。選んでいる途中なら、マークは選択の始まりなので動かさず、選択を伸ばす。
    pub fn leave_mark(&mut self) {
        if !self.view.is_mark_active() {
            self.push_mark();
        }
    }

    pub fn set_mark(&mut self, at: usize) {
        self.view.push_mark(self.buffer.text().floor(at));
        self.view.selecting = Some(Shape::Text);
    }

    pub fn clear_mark(&mut self) {
        self.view.selecting = None;
    }

    /// リングの新しいマークへ戻る。リングが空なら今のマークへ。どちらも無ければ `false`。
    pub fn pop_mark(&mut self) -> bool {
        let Some(at) = self.view.mark_ring.pop().or(self.view.mark) else { return false };
        self.set_cursor(at);
        self.view.mark = Some(self.view.cursor);
        self.view.selecting = None;
        true
    }

    pub fn region(&self) -> Option<Range<usize>> {
        self.view.region(self.text())
    }

    /// 選んでいる、空でない続いた文字。矩形のときは `None` で、矩形を知らないコマンドが間の文字まで変えない。
    pub fn selection(&self) -> Option<Range<usize>> {
        self.region().filter(|r| !r.is_empty() && !self.view.is_rectangle())
    }
}

/// `range` の文字が、もう `with` と同じか。変わらないものを加えると、触っていないファイルに未保存の印が付く。
fn is_same(text: &Text, range: &Range<usize>, with: &str) -> bool {
    let mut left = with;
    range.len() == with.len()
        && text.chunks(range.clone()).all(|chunk| {
            let rest = left.strip_prefix(chunk);
            left = rest.unwrap_or_default();
            rest.is_some()
        })
}

fn normalized(s: &str) -> Cow<'_, str> {
    if s.contains('\r') { normalize_newlines(s.to_owned()).into() } else { s.into() }
}

//! Undo の履歴。本文には触らず、何をどう戻すかだけを持つ。

use std::collections::VecDeque;

use constants::editing::TYPING_GROUP_MAX_OPS;

/// 編集の種類。同じ種類の続きだけが 1 回の undo にまとまる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    /// 1 文字ずつの入力。続けて打つとまとまる。
    Insert,
    /// 続けて消すとまとまる。
    Delete,
    /// いつも独立した 1 回になる。
    Paste,
    Indent,
    Comment,
}

/// 1 回の置き換え。`before` / `after` はカーソルの位置。
#[derive(Clone, Debug)]
pub(crate) struct Op {
    pub at: usize,
    pub removed: String,
    pub inserted: String,
    pub before: usize,
    pub after: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Group {
    id: u64,
    kind: EditKind,
    pub ops: Vec<Op>,
    /// コマンドが明示した最後のカーソル。無ければ最後の操作の `after`。
    pub after: Option<usize>,
}

/// どの版を保存したか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavePoint(u64);

#[derive(Debug)]
pub(crate) struct History {
    done: VecDeque<Group>,
    undone: Vec<Group>,
    current: Option<Group>,
    next_id: u64,
    /// 上限で捨てた最後の群の番号。何も捨てていなければ 0。
    base: u64,
    saved: SavePoint,
    depth: usize,
    max: usize,
}

impl History {
    pub fn new(max: usize) -> Self {
        Self {
            done: VecDeque::new(),
            undone: Vec::new(),
            current: None,
            next_id: 1,
            base: 0,
            saved: SavePoint(0),
            depth: 0,
            max,
        }
    }

    pub fn set_max(&mut self, max: usize) {
        self.max = max;
        self.trim();
    }

    fn trim(&mut self) {
        while self.done.len() > self.max {
            self.base = self.done.pop_front().map_or(self.base, |g| g.id);
        }
    }

    pub fn len(&self) -> usize {
        self.done.len() + usize::from(self.current.is_some())
    }

    /// 編集を 1 つ加える。`explicit` はコマンドが決めたカーソル。
    pub fn record(&mut self, kind: EditKind, op: Op, explicit: Option<usize>) {
        self.undone.clear();
        if self.depth == 0 && !self.current.as_ref().is_some_and(|g| continues(g, kind, &op)) {
            self.finish_group();
        }
        let group = self.current.get_or_insert_with(|| {
            self.next_id += 1;
            Group { id: self.next_id - 1, kind, ops: Vec::new(), after: None }
        });
        group.ops.push(op);
        group.after = explicit;
    }

    /// 打っている途中の群を閉じる。次の編集は別の 1 回になる。
    pub fn finish_group(&mut self) {
        if self.depth == 0
            && let Some(group) = self.current.take()
        {
            self.done.push_back(group);
            self.trim();
        }
    }

    pub fn begin(&mut self) {
        self.finish_group();
        self.depth += 1;
    }

    pub fn commit(&mut self, cursor: usize) {
        self.depth -= 1;
        if self.depth == 0 {
            if let Some(group) = &mut self.current {
                group.after = Some(cursor);
            }
            self.finish_group();
        }
    }

    pub fn pop_undo(&mut self) -> Option<&Group> {
        self.finish_group();
        if self.depth > 0 {
            return None;
        }
        let group = self.done.pop_back()?;
        self.undone.push(group);
        self.undone.last()
    }

    pub fn pop_redo(&mut self) -> Option<&Group> {
        if self.depth > 0 {
            return None;
        }
        let group = self.undone.pop()?;
        self.done.push_back(group);
        self.done.back()
    }

    /// 次に作る群の番号。
    pub fn next_id(&mut self) -> u64 {
        self.finish_group();
        self.next_id
    }

    /// `first` 以後の群を 1 回の undo にまとめる (キーボードマクロの実行)。
    pub fn merge_since(&mut self, first: u64) {
        self.finish_group();
        let at = self.done.partition_point(|g| g.id < first);
        let mut tail = self.done.split_off(at).into_iter();
        if let Some(mut merged) = tail.next() {
            for group in tail {
                merged.id = group.id;
                merged.after = group.after;
                merged.ops.extend(group.ops);
            }
            merged.kind = EditKind::Paste;
            self.done.push_back(merged);
        }
    }

    fn top(&self) -> SavePoint {
        SavePoint(self.done.back().map_or(self.base, |g| g.id))
    }

    /// 今の版。保存を書き始める直前に取り、書き終えたら `mark_saved` へ渡す。
    pub fn save_point(&mut self) -> SavePoint {
        self.finish_group();
        self.top()
    }

    pub fn mark_saved(&mut self, at: SavePoint) {
        self.saved = at;
    }

    pub fn is_modified(&self) -> bool {
        self.current.is_some() || self.top() != self.saved
    }
}

/// 前の群の続きとしてまとめるか。語・文・括弧の切れ目で分け、思ったより多く戻らないようにする。
fn continues(group: &Group, kind: EditKind, op: &Op) -> bool {
    let Some(last) = group.ops.last() else { return false };
    if group.kind != kind {
        return false;
    }
    match kind {
        EditKind::Insert => {
            let (Some(prev), Some(next)) = (last.inserted.chars().next_back(), op.inserted.chars().next())
            else {
                return false;
            };
            let is_bracket = |c| "「」()（）[]{}".contains(c);
            let ends_phrase = "、。，．,.!?:;！？：；".contains(prev) && next != prev;
            last.after == op.at
                && prev.is_whitespace() == next.is_whitespace()
                && !ends_phrase
                && !is_bracket(prev)
                && !is_bracket(next)
                && group.ops.len() <= TYPING_GROUP_MAX_OPS
        }
        EditKind::Delete => op.at == last.at || op.at + op.removed.len() == last.at,
        EditKind::Paste | EditKind::Indent | EditKind::Comment => false,
    }
}

//! Undo の履歴。本文には触らず、何をどう戻すかだけを持つ。

use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;

use constants::display::UNDO_MOMENTS_MAX;
use constants::editing::{TYPING_GROUP_MAX_OPS, UNDO_SUMMARY_BYTES};
use text::Text;

/// 編集の種類。同じ種類の続きだけが 1 回の undo にまとまる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    /// 1 文字ずつの入力。続けて打つとまとまる。
    Insert,
    /// 続けて消すとまとまる。
    Delete,
    /// いつも独立した 1 回になる。
    Paste,
    /// 続けてずらすとまとまる。
    Indent,
    Comment,
}

/// 1 回の編集。`before` / `after` はカーソルの位置。
#[derive(Clone, Debug)]
pub(crate) struct Op {
    /// 前から順。
    places: Vec<Place>,
    /// 消した文字と入れた文字を、それぞれ続けて並べたもの。
    removed: String,
    inserted: String,
    pub before: usize,
    pub after: usize,
}

/// 1 か所の置き換え。位置は編集の前の本文でのもの。
#[derive(Clone, Copy, Debug)]
struct Place {
    at: usize,
    removed: usize,
    inserted: usize,
}

impl Op {
    /// `text` は編集の前の本文。
    pub fn new<S: AsRef<str>>(text: &Text, edits: &[(Range<usize>, S)], before: usize) -> Self {
        let mut op = Self {
            places: Vec::with_capacity(edits.len()),
            removed: String::new(),
            inserted: String::new(),
            before,
            after: before,
        };
        for (range, with) in edits {
            let with = with.as_ref();
            op.places.push(Place { at: range.start, removed: range.len(), inserted: with.len() });
            op.removed.extend(text.chunks(range.clone()));
            op.inserted.push_str(with);
        }
        op
    }

    /// もう一度行う編集。
    pub fn redo(&self) -> Vec<(Range<usize>, &str)> {
        let mut from = 0;
        let edits = self.places.iter().map(|p| {
            from += p.inserted;
            (p.at..p.at + p.removed, &self.inserted[from - p.inserted..from])
        });
        edits.collect()
    }

    /// 元に戻す編集。
    pub fn undo(&self) -> Vec<(Range<usize>, &str)> {
        let (mut from, mut inserted) = (0, 0);
        let edits = self.places.iter().map(|p| {
            // 手前までに入れた分と消した分だけ、編集の後の位置はずれている
            let at = p.at + inserted - from;
            from += p.removed;
            inserted += p.inserted;
            (at..at + p.inserted, &self.removed[from - p.removed..from])
        });
        edits.collect()
    }

    fn bytes(&self) -> usize {
        self.removed.len() + self.inserted.len() + self.places.len() * size_of::<Place>() + size_of::<Self>()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Group {
    id: u64,
    kind: EditKind,
    pub ops: Vec<Arc<Op>>,
    /// トランザクションが終わったときのカーソル。無ければ最後の操作の `after`。
    after: Option<usize>,
}

impl Group {
    pub fn before(&self) -> usize {
        self.ops.first().map_or(0, |op| op.before)
    }

    /// 消した文字と入れた文字。続けて打った分や消した分は、本文での並びにつなぐ。
    fn summary(&self) -> (String, String) {
        let (mut removed, mut inserted) = (String::new(), String::new());
        for (i, op) in self.ops.iter().enumerate() {
            let is_backward = i > 0 && op.after < self.ops[i - 1].after;
            if self.kind == EditKind::Delete && is_backward {
                removed.insert_str(0, head(&op.removed));
            } else {
                removed.push_str(head(&op.removed));
            }
            inserted.push_str(head(&op.inserted));
            // 見せるのは初めの方だけ
            if removed.len().max(inserted.len()) > UNDO_SUMMARY_BYTES {
                break;
            }
        }
        (removed, inserted)
    }

    pub fn after(&self) -> usize {
        self.after.or(self.ops.last().map(|op| op.after)).unwrap_or(0)
    }
}

/// 見せるのに足りるだけの、初めの方。
fn head(s: &str) -> &str {
    &s[..s.floor_char_boundary(UNDO_SUMMARY_BYTES)]
}

/// 履歴の中の一時点。`edits` 回の編集を終えたところ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Moment {
    pub id: u64,
    pub inserted: String,
    pub removed: String,
    /// 履歴の始まりなら 0。
    pub edits: usize,
    /// 今より先。やり直せば着く。
    pub is_undone: bool,
    pub is_current: bool,
    pub is_saved: bool,
}

/// 本文の版。undo で戻れば、前と同じ版になる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Version(u64);

#[derive(Clone, Debug)]
pub(crate) struct History {
    done: VecDeque<Group>,
    undone: Vec<Group>,
    current: Option<Group>,
    next_id: u64,
    /// 上限で捨てた最後の群の番号。何も捨てていなければ 0。
    base: u64,
    saved: Version,
    depth: usize,
    /// 持っている操作の大きさの合計。
    bytes: usize,
}

impl History {
    pub fn new() -> Self {
        Self {
            done: VecDeque::new(),
            undone: Vec::new(),
            current: None,
            next_id: 1,
            base: 0,
            saved: Version(0),
            depth: 0,
            bytes: 0,
        }
    }

    /// すべて忘れる。
    pub fn forget(&mut self) {
        self.finish_group();
        self.done.clear();
        self.undone.clear();
        (self.bytes, self.base) = (0, self.next_id);
        self.next_id += 1;
    }

    /// 新しい方から `max` 回分だけを残す。
    pub fn keep(&mut self, max: usize) {
        while self.len() > max && !self.done.is_empty() {
            self.drop_oldest();
        }
    }

    fn drop_oldest(&mut self) {
        let Some(group) = self.done.pop_front() else { return };
        self.bytes -= bytes(&group);
        self.base = group.id;
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// 今から遠い方から `excess` 以上を捨て、捨てた量を返す。戻す方もやり直す方も、`keep` 回分は残す。
    pub fn shed(&mut self, excess: usize, keep: usize) -> usize {
        self.finish_group();
        let before = self.bytes;
        while before - self.bytes < excess && self.done.len() > keep {
            self.drop_oldest();
        }
        // やり直す分は、次に何か打てば消えるもの。それでも、戻しただけで読んでいるバッファには残り続ける
        let mut spared = self.undone.len();
        while before - self.bytes < excess && spared > keep {
            spared -= 1;
            self.bytes -= bytes(&self.undone[self.undone.len() - 1 - spared]);
        }
        self.undone.drain(..self.undone.len() - spared);
        before - self.bytes
    }

    pub fn len(&self) -> usize {
        self.done.len() + usize::from(self.current.is_some())
    }

    /// やり直す分を忘れる。
    pub fn forget_undone(&mut self) {
        self.bytes -= self.undone.drain(..).map(|g| bytes(&g)).sum::<usize>();
    }

    /// 編集を 1 つ加える。
    pub fn record(&mut self, kind: EditKind, op: Op) {
        self.forget_undone();
        self.bytes += op.bytes();
        if self.depth == 0 && !self.current.as_ref().is_some_and(|g| continues(g, kind, &op)) {
            self.finish_group();
        }
        let group = self.current.get_or_insert_with(|| {
            self.next_id += 1;
            Group { id: self.next_id - 1, kind, ops: Vec::new(), after: None }
        });
        group.ops.push(Arc::new(op));
    }

    /// 打っている途中の群を閉じる。次の編集は別の 1 回になる。
    pub fn finish_group(&mut self) {
        if self.depth == 0
            && let Some(group) = self.current.take()
        {
            self.done.push_back(group);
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

    /// 新しい順の、移れる時点。最後は、覚えているうちでいちばん古い本文。多ければ、今のまわりだけ。
    pub fn moments(&self) -> Vec<Moment> {
        let skipped = self.skipped();
        let now = self.current.as_ref().map_or(self.top().0, |g| g.id);
        let done = self.done.iter().chain(&self.current).rev().map(|g| (g, false));
        let groups = self.undone.iter().map(|g| (g, true)).chain(done);
        let mut moments: Vec<_> = groups
            .skip(skipped)
            .take(UNDO_MOMENTS_MAX)
            .map(|(group, is_undone)| {
                let (removed, inserted) = group.summary();
                Moment {
                    id: group.id,
                    inserted,
                    removed,
                    edits: group.ops.len(),
                    is_undone,
                    ..Moment::default()
                }
            })
            .collect();
        if self.undone.len() + self.len() < skipped + UNDO_MOMENTS_MAX {
            moments.push(Moment { id: self.base, ..Moment::default() });
        }
        for moment in &mut moments {
            moment.is_current = moment.id == now;
            // 打っている途中の群は、まだどの保存とも同じでない
            moment.is_saved =
                moment.id == self.saved.0 && self.current.as_ref().is_none_or(|g| g.id != moment.id);
        }
        moments
    }

    /// 今の時点は、`moments` の何番目か。
    pub fn now_at(&self) -> usize {
        self.undone.len() - self.skipped()
    }

    /// `moments` に入れない、先の方の時点の数。
    fn skipped(&self) -> usize {
        self.undone.len().saturating_sub(UNDO_MOMENTS_MAX / 2)
    }

    /// その時点へ行くのに戻す回数。負なら、やり直す回数。
    pub fn steps_to(&mut self, id: u64) -> Option<i64> {
        self.finish_group();
        if id == self.top().0 {
            return Some(0);
        }
        if let Some(at) = self.undone.iter().rev().position(|g| g.id == id) {
            return Some(-(at as i64) - 1);
        }
        let newer = self.done.iter().rev().take_while(|g| g.id != id).count();
        (newer < self.done.len() || id == self.base).then_some(newer as i64)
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

    fn top(&self) -> Version {
        Version(self.done.back().map_or(self.base, |g| g.id))
    }

    /// 今の版。保存を書き始める直前に取り、書き終えたら `mark_saved` へ渡す。
    pub fn version(&mut self) -> Version {
        self.finish_group();
        self.top()
    }

    pub fn saved_version(&self) -> Version {
        self.saved
    }

    pub fn mark_saved(&mut self, at: Version) {
        self.saved = at;
    }

    pub fn is_modified(&self) -> bool {
        self.current.is_some() || self.top() != self.saved
    }
}

fn bytes(group: &Group) -> usize {
    group.ops.iter().map(|op| op.bytes()).sum()
}

/// 前の群の続きとしてまとめるか。語・文・括弧の切れ目で分け、思ったより多く戻らないようにする。
fn continues(group: &Group, kind: EditKind, op: &Op) -> bool {
    let Some(last) = group.ops.last().filter(|_| group.kind == kind) else { return false };
    if kind == EditKind::Indent {
        return true;
    }
    let ([was], [is]) = (&last.places[..], &op.places[..]) else { return false };
    match kind {
        EditKind::Insert => {
            let (Some(prev), Some(next)) = (last.inserted.chars().next_back(), op.inserted.chars().next())
            else {
                return false;
            };
            let is_bracket = |c| "「」()（）[]{}".contains(c);
            let ends_phrase = "、。，．,.!?:;！？：；".contains(prev) && next != prev;
            last.after == is.at
                && prev.is_whitespace() == next.is_whitespace()
                && !ends_phrase
                && !is_bracket(prev)
                && !is_bracket(next)
                && group.ops.len() <= TYPING_GROUP_MAX_OPS
        }
        EditKind::Delete => is.at == was.at || is.at + is.removed == was.at,
        _ => false,
    }
}

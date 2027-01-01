//! 読み直したファイルの内容にするための編集。大きなファイルでも画面を止めないよう、当てる直前までを裏で済ませる。

use std::ops::Range;

use text::{Difference, LineEnding, Patch, Text, normalize_newlines};

use crate::model::undo::Op;

/// 読み直しを頼んだときの本文と、その版。
#[derive(Clone, Debug)]
pub struct Basis {
    pub text: Text,
    pub seq: u64,
}

/// `Basis` を、ファイルの内容にする編集。違う所だけを変える。本文がもう `Basis` と違えば、当てられない。
#[derive(Clone, Debug)]
pub struct Revision {
    pub(crate) basis: Basis,
    text: Text,
    changes: Vec<Difference>,
    pub(crate) patch: Patch,
    pub(crate) op: Op,
    /// 内容に改行が無ければ `None`。
    pub(crate) line_ending: Option<LineEnding>,
    pub(crate) is_mixed: bool,
}

impl Revision {
    /// 時間が掛かるので、裏のスレッドで呼ぶ。
    pub fn new(basis: Basis, content: String) -> Self {
        Self::with(basis, content, Text::difference)
    }

    /// 違う所を 1 か所にまとめる。細かく比べないので、画面のスレッドで呼んでよい。
    pub(crate) fn rough(basis: Basis, content: String) -> Self {
        Self::with(basis, content, |old, new| old.rough_difference(new).into_iter().collect())
    }

    fn with(basis: Basis, content: String, difference: fn(&Text, &str) -> Vec<Difference>) -> Self {
        let (line_ending, is_mixed) = (LineEnding::detect(&content), LineEnding::is_mixed(&content));
        let content = normalize_newlines(content);
        let changes = difference(&basis.text, &content);
        let edits: Vec<_> = changes.iter().map(|c| (c.old.clone(), &content[c.new.clone()])).collect();
        let op = Op::new(&basis.text, &edits, 0);
        let mut text = basis.text.clone();
        let patch = text.edit(&edits);
        Self { basis, text, changes, patch, op, line_ending, is_mixed }
    }

    /// 編集した後の本文。
    pub fn text(&self) -> &Text {
        &self.text
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// 書き換わった中にあった位置を、新しい本文の、同じ行と桁に置く。外なら `None`。
    pub(crate) fn place(&self, at: usize) -> Option<usize> {
        let before = &self.basis.text;
        let next = self.changes.partition_point(|c| c.old.end <= at);
        let change = self.changes.get(next).filter(|c| c.old.contains(&at))?;
        let (from, line) = (before.line_of(change.old.start), before.line_of(at));
        let last = self.text.line_of(change.new.end.max(change.new.start + 1) - 1);
        let line: Range<usize> =
            self.text.line_range((self.text.line_of(change.new.start) + line - from).min(last));
        // 桁は文字で数える。バイトで数えると、日本語から英字に変わった行で、先へずれる
        let column = before.slice(before.line_start(before.line_of(at))..at).chars().count();
        let found = self.text.slice(line.clone());
        Some(line.start + found.char_indices().nth(column).map_or(found.len(), |(at, _)| at))
    }
}

//! キルリング。切り取った文字を新しい順に持つ。

use std::collections::VecDeque;

use text::normalize_newlines;

use crate::model::view::Shape;

/// 切り取った文字。矩形なら、1 行が矩形の 1 行になる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kill {
    pub text: String,
    pub shape: Shape,
}

impl<S: Into<String>> From<S> for Kill {
    fn from(text: S) -> Self {
        Self { text: normalize_newlines(text.into()), shape: Shape::Text }
    }
}

impl Kill {
    pub fn rectangle(rows: &[String]) -> Self {
        Self { text: rows.join("\n"), shape: Shape::Rectangle }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KillSide {
    /// 前のキルの後ろにつなぐ (C-k の続き)。
    After,
    /// 前のキルの前につなぐ (M-Backspace の続き)。
    Before,
}

#[derive(Debug)]
pub struct KillRing {
    /// 番号と、切り取った文字。番号は、ほかのものが積まれても変わらない。
    entries: VecDeque<(u64, Kill)>,
    pointer: usize,
    max: usize,
    next: u64,
    /// 中身が変わるたびに増える。
    version: u64,
}

impl KillRing {
    pub fn new(max: usize) -> Self {
        Self { entries: VecDeque::new(), pointer: 0, max, next: 0, version: 0 }
    }

    /// 先頭と同じものなら積まない。
    pub fn push(&mut self, kill: impl Into<Kill>) {
        let kill = kill.into();
        if kill.text.is_empty() {
            return;
        }
        self.pointer = 0;
        if self.entries.front().is_none_or(|(_, first)| *first != kill) {
            self.entries.push_front((self.next, kill));
            self.next += 1;
            self.version += 1;
            self.entries.truncate(self.max);
        }
    }

    /// 直前のキルにつなぐ。空のリングと、矩形の後なら新しく積む。
    pub fn append(&mut self, text: &str, side: KillSide) {
        let top = self.entries.front_mut().map(|(_, k)| k).filter(|k| k.shape == Shape::Text);
        let Some(Kill { text: top, .. }) = top else { return self.push(text) };
        let text = normalize_newlines(text.to_owned());
        match side {
            KillSide::After => top.push_str(&text),
            KillSide::Before => top.insert_str(0, &text),
        }
        self.pointer = 0;
        self.version += 1;
    }

    pub fn current(&self) -> Option<&Kill> {
        self.entries.get(self.pointer).map(|(_, k)| k)
    }

    /// 最後に切り取った矩形。
    pub fn last_rectangle(&self) -> Option<&Kill> {
        self.iter().find(|k| k.shape == Shape::Rectangle)
    }

    /// 1 つ古いものへ移る。最後まで行ったら先頭へ戻る。
    pub fn rotate(&mut self) -> Option<&Kill> {
        if !self.entries.is_empty() {
            self.pointer = (self.pointer + 1) % self.entries.len();
        }
        self.current()
    }

    pub fn set_max(&mut self, max: usize) {
        self.max = max;
        self.version += 1;
        self.entries.truncate(max);
        self.pointer = self.pointer.min(self.entries.len().saturating_sub(1));
    }

    pub fn iter(&self) -> impl Iterator<Item = &Kill> {
        self.numbered().map(|(_, k)| k)
    }

    pub(crate) fn numbered(&self) -> impl Iterator<Item = (u64, &Kill)> {
        self.entries.iter().map(|(n, k)| (*n, k))
    }

    pub(crate) fn version(&self) -> u64 {
        self.version
    }
}

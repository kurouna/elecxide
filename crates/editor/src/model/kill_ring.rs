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
    entries: VecDeque<Kill>,
    pointer: usize,
    max: usize,
}

impl KillRing {
    pub fn new(max: usize) -> Self {
        Self { entries: VecDeque::new(), pointer: 0, max }
    }

    /// 先頭と同じものなら積まない。
    pub fn push(&mut self, kill: impl Into<Kill>) {
        let kill = kill.into();
        if kill.text.is_empty() {
            return;
        }
        self.pointer = 0;
        if self.entries.front() != Some(&kill) {
            self.entries.push_front(kill);
            self.entries.truncate(self.max);
        }
    }

    /// 直前のキルにつなぐ。空のリングと、矩形の後なら新しく積む。
    pub fn append(&mut self, text: &str, side: KillSide) {
        let top = self.entries.front_mut().filter(|k| k.shape == Shape::Text);
        let Some(Kill { text: top, .. }) = top else { return self.push(text) };
        let text = normalize_newlines(text.to_owned());
        match side {
            KillSide::After => top.push_str(&text),
            KillSide::Before => top.insert_str(0, &text),
        }
        self.pointer = 0;
    }

    pub fn current(&self) -> Option<&Kill> {
        self.entries.get(self.pointer)
    }

    /// 最後に切り取った矩形。
    pub fn last_rectangle(&self) -> Option<&Kill> {
        self.entries.iter().find(|k| k.shape == Shape::Rectangle)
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
        self.entries.truncate(max);
        self.pointer = self.pointer.min(self.entries.len().saturating_sub(1));
    }

    pub fn iter(&self) -> impl Iterator<Item = &Kill> {
        self.entries.iter()
    }
}

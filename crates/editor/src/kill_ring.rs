//! キルリング。切り取った文字を新しい順に持つ。

use std::collections::VecDeque;

use text::normalize_newlines;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KillSide {
    /// 前のキルの後ろにつなぐ (C-k の続き)。
    After,
    /// 前のキルの前につなぐ (M-Backspace の続き)。
    Before,
}

#[derive(Debug)]
pub struct KillRing {
    entries: VecDeque<String>,
    pointer: usize,
    max: usize,
}

impl KillRing {
    pub fn new(max: usize) -> Self {
        Self { entries: VecDeque::new(), pointer: 0, max }
    }

    /// 先頭と同じ文字なら積まない。
    pub fn push(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let text = normalize_newlines(text.to_owned());
        self.pointer = 0;
        if self.entries.front() != Some(&text) {
            self.entries.push_front(text);
            self.entries.truncate(self.max);
        }
    }

    /// 直前のキルにつなぐ。空のリングなら新しく積む。
    pub fn append(&mut self, text: &str, side: KillSide) {
        let Some(top) = self.entries.front_mut() else { return self.push(text) };
        let text = normalize_newlines(text.to_owned());
        match side {
            KillSide::After => top.push_str(&text),
            KillSide::Before => top.insert_str(0, &text),
        }
        self.pointer = 0;
    }

    pub fn current(&self) -> Option<&str> {
        self.entries.get(self.pointer).map(String::as_str)
    }

    /// 1 つ古いものへ移る。最後まで行ったら先頭へ戻る。
    pub fn rotate(&mut self) -> Option<&str> {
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

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(String::as_str)
    }
}

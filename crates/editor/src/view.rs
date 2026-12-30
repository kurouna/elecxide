use std::ops::Range;

use constants::editing::MARK_RING_MAX;
use text::{Change, Text};

use crate::buffer::{Buffer, BufferId};

/// 縦に動くときに保つ横の位置。カーソルがほかの理由で動いたら使わない。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Goal {
    pub x: f32,
    pub cursor: usize,
}

/// 画面の上端が本文のどこにあるか。全体の高さを持たないので、ファイルの大きさで動きも精度も変わらない。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Anchor {
    /// 上端の行にある本文の位置。
    pub at: usize,
    /// その行がどれだけ上に隠れているか (0 以上 1 未満、行の高さに対する割合)。
    pub hidden: f64,
}

/// 1 つのペインで 1 つのバッファを見ている状態。
#[derive(Clone, Debug)]
pub struct View {
    pub buffer: BufferId,
    pub(crate) cursor: usize,
    pub(crate) mark: Option<usize>,
    pub(crate) mark_active: bool,
    pub(crate) mark_ring: Vec<usize>,
    pub(crate) goal: Option<Goal>,
    pub(crate) top: Anchor,
    /// カーソルのある行を左へずらす幅。
    pub(crate) scroll_x: f32,
    /// どの変更まで追い付いたか。
    seen: u64,
}

impl View {
    pub fn new(id: BufferId, buffer: &Buffer) -> Self {
        Self {
            buffer: id,
            cursor: buffer.text().floor(buffer.last_point),
            mark: None,
            mark_active: false,
            mark_ring: Vec::new(),
            goal: None,
            top: Anchor::default(),
            scroll_x: 0.,
            seen: buffer.log().seq(),
        }
    }

    /// 選択を外した写し。ペインを分けたときの、新しい側。
    pub(crate) fn unselected(&self) -> Self {
        Self { mark_active: false, ..self.clone() }
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn mark(&self) -> Option<usize> {
        self.mark
    }

    pub fn is_mark_active(&self) -> bool {
        self.mark_active
    }

    pub fn mark_ring(&self) -> &[usize] {
        &self.mark_ring
    }

    /// ほかのビューや undo が変えた本文に追い付く。
    pub fn catch_up(&mut self, buffer: &Buffer) {
        if self.seen == buffer.log().seq() {
            return;
        }
        let text = buffer.text();
        match buffer.log().since(self.seen) {
            Some(changes) => {
                for c in changes {
                    self.cursor = shift_behind(c, self.cursor);
                    self.shift_others(c);
                }
            }
            None => {
                self.cursor = text.floor(self.cursor);
                self.mark = self.mark.map(|m| text.floor(m));
                self.mark_active = false;
                self.mark_ring.iter_mut().for_each(|m| *m = text.floor(*m));
            }
        }
        self.top.at = text.floor(self.top.at);
        self.seen = buffer.log().seq();
    }

    /// 自分が加えた変更。カーソルは呼び出し側が決める。
    pub(crate) fn follow_own(&mut self, change: &Change, seq: u64) {
        self.shift_others(change);
        self.mark_active = false;
        self.seen = seq;
    }

    fn shift_others(&mut self, change: &Change) {
        self.top.at = shift_behind(change, self.top.at);
        for m in self.mark.iter_mut().chain(&mut self.mark_ring) {
            *m = shift_behind(change, *m);
        }
    }

    pub(crate) fn push_mark(&mut self, at: usize) {
        if self.mark == Some(at) {
            return;
        }
        if let Some(old) = self.mark.replace(at) {
            self.mark_ring.push(old);
            if self.mark_ring.len() > MARK_RING_MAX {
                self.mark_ring.remove(0);
            }
        }
    }

    /// 選んでいる範囲 (空の範囲もある)。マークが有効なときだけ。
    pub fn region(&self, text: &Text) -> Option<Range<usize>> {
        let mark = self.mark.filter(|_| self.mark_active)?;
        Some(text.clip(self.cursor.min(mark)..self.cursor.max(mark)))
    }
}

/// 位置ちょうどへの挿入では動かない (`Change::shift` は後ろへ動く)。
fn shift_behind(change: &Change, at: usize) -> usize {
    if at <= change.start { at } else { change.shift(at) }
}

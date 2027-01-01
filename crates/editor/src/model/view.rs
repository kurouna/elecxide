use std::ops::Range;

use constants::editing::MARK_RING_MAX;
use text::{Bias, LineCol, Patch, Text};
use transform::Rectangle;

use crate::model::buffer::{Buffer, BufferId};
use crate::model::marks::added::Added;
use crate::model::marks::blocks::Part;
use crate::model::marks::line_marks::LineMarks;

/// 縦に動くときに保つ横の位置。カーソルがほかの理由で動いたら使わない。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Goal {
    pub x: f32,
    pub cursor: usize,
}

/// 画面の上端が本文のどこにあるか。全体の高さを持たないので、ファイルの大きさで動きも精度も変わらない。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Anchor {
    /// 上端の段にある本文の位置。
    pub at: usize,
    /// 足した段なら、その番号。本文の段なら、`at` にある差し込みのどこから始まるか。
    pub part: Part,
    /// その段がどれだけ上に隠れているか (0 以上 1 未満、段の高さに対する割合)。
    pub hidden: f64,
}

impl Default for Anchor {
    fn default() -> Self {
        Self { at: 0, part: Part::Above(0), hidden: 0. }
    }
}

/// 選択とキルの形。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    /// 続いた文字。
    #[default]
    Text,
    /// 矩形。
    Rectangle,
}

/// 1 つのペインで 1 つのバッファを見ている状態。
#[derive(Clone, Debug)]
pub struct View {
    pub buffer: BufferId,
    pub(crate) cursor: usize,
    pub(crate) mark: Option<usize>,
    /// 選んでいるなら、その形。
    pub(crate) selecting: Option<Shape>,
    pub(crate) mark_ring: Vec<usize>,
    pub(crate) goal: Option<Goal>,
    /// 折り返しによらず行を移る間、保つ桁と、そのときのカーソル。
    pub(crate) column: Option<(usize, usize)>,
    pub(crate) top: Anchor,
    /// カーソルのある行を左へずらす幅。
    pub(crate) scroll_x: f32,
    pub(crate) added: Added,
    /// 比べている間だけの、行の印。
    pub(crate) line_marks: Option<LineMarks>,
    /// 読み終わったら行く所。ファイルを読んでいる間だけある。
    pub(crate) landing: Option<LineCol>,
    /// カーソルの所は決まったが、画面の上端はまだ。見せるときに決める。
    pub(crate) is_unplaced: bool,
    /// どの変更まで追い付いたか。
    seen: u64,
}

impl View {
    /// 縦に動く間だけ保つ、横の位置を忘れる。
    pub(crate) fn forget_column(&mut self) {
        (self.goal, self.column) = (None, None);
    }

    pub fn new(id: BufferId, buffer: &Buffer) -> Self {
        Self {
            buffer: id,
            cursor: buffer.text().floor(buffer.last_point),
            mark: None,
            selecting: None,
            mark_ring: Vec::new(),
            goal: None,
            column: None,
            top: Anchor::default(),
            scroll_x: 0.,
            added: Added::default(),
            line_marks: None,
            landing: None,
            is_unplaced: false,
            seen: buffer.log().seq(),
        }
    }

    /// 決めた所から見る。まだ読んでいなければ、読み終わったときに行く。
    pub(crate) fn starting(id: BufferId, buffer: &Buffer, at: LineCol) -> Self {
        let mut view = Self { landing: Some(at), ..Self::new(id, buffer) };
        view.land(buffer);
        view
    }

    /// 選択を外した写し。ペインを分けたときの、新しい側。
    pub(crate) fn unselected(&self) -> Self {
        Self { selecting: None, ..self.bare() }
    }

    /// 同じ本文を持つ、写しのバッファを、同じ所から見る。
    pub(crate) fn onto(&self, copy: BufferId, buffer: &Buffer) -> Self {
        Self { buffer: copy, seen: buffer.log().seq(), ..self.unselected() }
    }

    /// 機能が足した段と印を除いた写し。足した機能は、写しがあることを知らない。
    pub(crate) fn bare(&self) -> Self {
        Self { added: Added::default(), line_marks: None, mark_ring: self.mark_ring.clone(), ..*self }
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn mark(&self) -> Option<usize> {
        self.mark
    }

    pub fn is_mark_active(&self) -> bool {
        self.selecting.is_some()
    }

    pub fn is_rectangle(&self) -> bool {
        self.selecting == Some(Shape::Rectangle)
    }

    pub fn mark_ring(&self) -> &[usize] {
        &self.mark_ring
    }

    /// 読み終わっていれば、行く所に着く。
    fn land(&mut self, buffer: &Buffer) {
        if let Some(at) = self.landing.take_if(|_| !buffer.is_unread) {
            (self.cursor, self.seen) = (buffer.text().offset_of(at), buffer.log().seq());
            self.is_unplaced = true;
        }
    }

    /// ほかのビューや undo が変えた本文に追い付く。
    pub fn catch_up(&mut self, buffer: &Buffer) {
        self.land(buffer);
        self.line_marks.iter_mut().for_each(|marks| marks.catch_up(buffer.log()));
        if self.seen == buffer.log().seq() {
            return;
        }
        let text = buffer.text();
        match buffer.log().since(self.seen) {
            Some(patches) => {
                for patch in patches {
                    self.cursor = patch.shift(self.cursor, buffer.cursor_bias());
                    self.shift_others(patch);
                }
            }
            None => {
                self.cursor = text.floor(self.cursor);
                self.mark = self.mark.map(|m| text.floor(m));
                self.selecting = None;
                self.mark_ring.iter_mut().for_each(|m| *m = text.floor(*m));
            }
        }
        self.top.at = text.floor(self.top.at);
        self.seen = buffer.log().seq();
    }

    /// 自分が加えた変更。カーソルは呼び出し側が決める。
    pub(crate) fn follow_own(&mut self, patch: &Patch, seq: u64) {
        self.shift_others(patch);
        self.selecting = None;
        self.seen = seq;
    }

    fn shift_others(&mut self, patch: &Patch) {
        self.top.at = patch.shift(self.top.at, Bias::Before);
        for m in self.mark.iter_mut().chain(&mut self.mark_ring) {
            *m = patch.shift(*m, Bias::Before);
        }
    }

    /// 選んでいる矩形。
    pub(crate) fn rectangle(&self, text: &Text, tab_width: usize) -> Option<Rectangle> {
        let mark = self.mark.filter(|_| self.is_rectangle())?;
        Rectangle::between(text, self.cursor, mark, tab_width)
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

    /// カーソルとマークの間 (空の範囲もある)。マークが有効なときだけ。矩形なら、対角の間になる。
    pub fn region(&self, text: &Text) -> Option<Range<usize>> {
        let mark = self.mark.filter(|_| self.is_mark_active())?;
        Some(text.clip(self.cursor.min(mark)..self.cursor.max(mark)))
    }
}

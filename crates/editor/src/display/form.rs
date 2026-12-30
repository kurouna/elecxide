//! 書式のある文書を、画面の広さに合わせる。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use constants::preview::{BAR_COLUMNS, CELL_GAP, CODE_MARGIN, LEAST_COLUMNS};
use document::{Align, Form, LineKind, LineLook, Picture, share};
use style::Face;
use text::Wrap;

use super::rows::Screen;

/// 段に添える線か地。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub kind: StrokeKind,
    pub x: f32,
    pub width: f32,
    pub face: Face,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrokeKind {
    /// 段の上から下まで塗る。
    Fill,
    /// 段の高さの真ん中の線。
    Middle,
    /// 段の下の線。
    Bottom,
}

/// 表の欄の置き場所。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place {
    pub x: f32,
    pub width: f32,
    pub align: Align,
    /// 欄の中で折り返す。
    pub is_narrowed: bool,
}

/// 画面に合わせた絵。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FittedPicture {
    pub line: usize,
    pub x: f32,
    pub width: f32,
    pub height: f32,
    /// 使う段の数。1 段目は、行そのもの。
    pub rows: usize,
    pub picture: Arc<Picture>,
}

/// 絵を、`width` と 1 画面に収まるまで縮める。大きくはしない。
pub(crate) fn fit_pictures(
    form: &Form,
    column: f32,
    screen: &Screen,
    line_height: f32,
) -> Vec<FittedPicture> {
    // 段の数は端数を切り捨てる。絵の下の端まで、1 度に見える
    let tallest = screen.rows.floor().max(1.) * line_height;
    let fit = |(line, picture): &(usize, Arc<Picture>)| {
        let indent = form.looks.get(*line).map_or(0, |look| look.indent);
        let x = indent as f32 * column;
        // 本文と同じく、右端にカーソルの 1 桁を残す
        let room = (screen.width - column - x).max(column);
        let scale = (room / picture.width).min(tallest / picture.height).min(1.);
        let (width, height) = (picture.width * scale, picture.height * scale);
        let rows = ((height / line_height).ceil() as usize).max(1);
        FittedPicture { line: *line, x, width, height, rows, picture: picture.clone() }
    };
    form.pictures.iter().map(fit).collect()
}

pub(crate) struct FittedForm {
    form: Rc<Form>,
    /// 1 桁の幅。
    column: f32,
    width: f32,
    tables: RefCell<BTreeMap<usize, Rc<[Place]>>>,
}

impl FittedForm {
    pub fn new(form: Rc<Form>, column: f32, width: f32) -> Self {
        Self { form, column, width, tables: RefCell::default() }
    }

    pub fn look(&self, line: usize) -> &LineLook {
        const PLAIN: &LineLook = &LineLook::PLAIN;
        self.form.looks.get(line).unwrap_or(PLAIN)
    }

    /// 行の下げ幅。
    fn edge(&self, look: &LineLook) -> f32 {
        look.indent as f32 * self.column
    }

    fn code_margin(&self, look: &LineLook) -> f32 {
        if matches!(look.kind, LineKind::Code(_)) { CODE_MARGIN * self.column } else { 0. }
    }

    /// 文字の始まる横位置。
    pub fn left(&self, look: &LineLook) -> f32 {
        self.edge(look) + self.code_margin(look)
    }

    /// 折り返し方と、ふつうの大きさの文字で数えた幅。
    pub fn wrap(&self, look: &LineLook) -> (Wrap, f32) {
        let wrap = if matches!(look.kind, LineKind::Code(_)) { Wrap::Char } else { Wrap::Word };
        let width = (self.width - self.left(look) - self.code_margin(look)) / look.size;
        (wrap, width.max(LEAST_COLUMNS * self.column))
    }

    /// 表の行なら、欄の置き場所。
    pub fn columns(&self, look: &LineLook) -> Option<Rc<[Place]>> {
        let LineKind::Row(table) = look.kind else { return None };
        if let Some(known) = self.tables.borrow().get(&table) {
            return Some(known.clone());
        }
        let columns = &self.form.tables.get(table)?.columns;
        let naturals: Vec<_> = columns.iter().map(|c| c.width as f32 * self.column).collect();
        let left = self.edge(look);
        let gap = CELL_GAP * self.column;
        let room = self.width - left - gap * naturals.len().saturating_sub(1) as f32;
        let mut x = left;
        let widths = share(&naturals, room, LEAST_COLUMNS * self.column);
        let places = columns.iter().zip(widths.iter().zip(&naturals)).map(|(column, (width, natural))| {
            let place = Place { x, width: *width, align: column.align, is_narrowed: width < natural };
            x += width + gap;
            place
        });
        let places: Rc<[Place]> = places.collect();
        self.tables.borrow_mut().insert(table, places.clone());
        Some(places)
    }

    /// 段に添える線と地。`is_last` は、行の最後の段。
    pub fn strokes(&self, look: &LineLook, is_last: bool) -> Vec<Stroke> {
        let left = self.edge(look);
        let across = |kind, face| Stroke { kind, x: left, width: (self.width - left).max(0.), face };
        let bar = |at: &usize| Stroke {
            kind: StrokeKind::Fill,
            x: *at as f32 * self.column,
            width: BAR_COLUMNS * self.column,
            face: Face::Line,
        };
        let mut strokes: Vec<_> = look.bars.iter().map(bar).collect();
        match look.kind {
            LineKind::Code(_) => strokes.push(across(StrokeKind::Fill, Face::CodeBlock)),
            LineKind::Rule => strokes.push(across(StrokeKind::Middle, Face::Line)),
            LineKind::Text | LineKind::Row(_) => {}
        }
        if look.is_underlined && is_last {
            let line = across(StrokeKind::Bottom, Face::Line);
            let end = self.columns(look).and_then(|c| c.last().map(|c| c.x + c.width));
            strokes.push(Stroke { width: end.map_or(line.width, |end| end - left), ..line });
        }
        strokes
    }
}

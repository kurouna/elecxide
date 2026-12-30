//! `Editor` が呼び出しの間だけ借りる、外の世界。

use std::ops::Deref;
use std::rc::Rc;

use text::{byte_at_column, column_at_byte};
use transform::DateTime;

/// 行の中の横の位置 (ピクセル)。日本語の代替フォントは半角 2 つ分とは限らないので、描く側の実測を使う。
pub trait TextMeasure {
    fn x_at(&self, line: &str, byte: usize) -> f32;
    /// `x` にある文字の始まり。行より右は行末。
    fn byte_at(&self, line: &str, x: f32) -> usize;
    /// 書記素 1 つの幅。何度も呼ばれるので、描く側は覚えておく。
    fn advance(&self, grapheme: &str) -> f32 {
        self.x_at(grapheme, grapheme.len())
    }
    /// 別の書体での実測。書体を選べない所では、今の書体のまま。
    fn in_fonts(&self, _families: &[String]) -> Option<Rc<dyn TextMeasure>> {
        None
    }
}

/// 借りた実測か、バッファの書体に替えたもの。
#[derive(Clone)]
pub(crate) enum Measure<'a> {
    Given(&'a dyn TextMeasure),
    Own(Rc<dyn TextMeasure>),
}

impl<'a> Measure<'a> {
    pub fn new(measure: &'a dyn TextMeasure, families: &[String]) -> Self {
        let own = if families.is_empty() { None } else { measure.in_fonts(families) };
        own.map_or(Self::Given(measure), Self::Own)
    }
}

impl<'a> Deref for Measure<'a> {
    type Target = dyn TextMeasure + 'a;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Given(measure) => *measure,
            Self::Own(measure) => &**measure,
        }
    }
}

pub trait Host: TextMeasure {
    fn clipboard(&mut self) -> Option<String>;
    fn set_clipboard(&mut self, text: &str);
    /// その土地の今の時刻。
    fn now(&self) -> DateTime;
}

/// 半角 1・全角 2 の升目で数える。画面の無いところで使う。
#[derive(Clone, Copy, Debug)]
pub struct Cells {
    pub tab_width: usize,
}

impl TextMeasure for Cells {
    fn x_at(&self, line: &str, byte: usize) -> f32 {
        column_at_byte(line, byte, self.tab_width) as f32
    }

    fn byte_at(&self, line: &str, x: f32) -> usize {
        byte_at_column(line, x.max(0.) as usize, self.tab_width)
    }
}

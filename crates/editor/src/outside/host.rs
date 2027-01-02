//! `Editor` が呼び出しの間だけ借りる、外の世界。

use std::ops::{Deref, Range};
use std::rc::Rc;
use std::time::Duration;

use text::{byte_at_column, column_at_byte};
use transform::DateTime;

/// 行の中の横の位置 (ピクセル)。日本語の代替フォントは半角 2 つ分とは限らないので、描く側の実測を使う。
///
/// 行の幅は `width` で求める。`x_at` に行末を渡すと、右から左へ書く行では左端が返る。
pub trait TextMeasure {
    /// カーソルを置く横位置。
    fn x_at(&self, line: &str, byte: usize) -> f32;
    fn width(&self, line: &str) -> f32;
    /// 太字での幅。
    fn strong_width(&self, line: &str) -> f32 {
        self.width(line)
    }
    /// `range` の文字が占める左端と右端。
    fn span(&self, line: &str, range: Range<usize>) -> (f32, f32);
    /// `x` にある文字の始まり。行より右は行末。
    fn byte_at(&self, line: &str, x: f32) -> usize;
    /// 書記素 1 つの幅。何度も呼ばれるので、描く側は覚えておく。
    fn advance(&self, grapheme: &str) -> f32 {
        self.width(grapheme)
    }
    /// 別の書体での実測。今の書体のままでよければ `None`。
    fn in_typeface(&self, _typeface: Typeface<'_>) -> Option<Rc<dyn TextMeasure>> {
        None
    }
}

/// 文字を組む書体。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typeface<'a> {
    /// 本文。空なら、設定のもの。
    Text(&'a [String]),
    /// 帯 (モードラインとタブ)。設定によらない。
    Bars,
    /// ミニバッファとエコー行。設定によらない。
    Field,
    /// サイドバーの一覧。設定によらない。
    List,
}

/// 借りた実測か、バッファの書体に替えたもの。
#[derive(Clone)]
pub enum Measure<'a> {
    Given(&'a dyn TextMeasure),
    Own(Rc<dyn TextMeasure>),
}

impl<'a> Measure<'a> {
    pub fn new(measure: &'a dyn TextMeasure, typeface: Typeface<'_>) -> Self {
        measure.in_typeface(typeface).map_or(Self::Given(measure), Self::Own)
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
    /// ほかのアプリがクリップボードに写した文字。最後に `set_clipboard` で入れたものなら `None`。
    fn clipboard(&mut self) -> Option<String>;
    /// 終わるのを待たずに戻る。
    fn set_clipboard(&mut self, text: &str);
    /// その土地の今の時刻。
    fn now(&self) -> DateTime;
    /// ISO 8601 の時刻を、その土地の時刻に直す。読めなければ `None`。
    fn local_time(&self, time: &str) -> Option<DateTime>;
    /// 起動してからの時間。
    fn uptime(&self) -> Duration;
    /// 乱数の種。呼ぶたびに違う。
    fn seed(&self) -> u64;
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

    fn width(&self, line: &str) -> f32 {
        self.x_at(line, line.len())
    }

    fn span(&self, line: &str, range: Range<usize>) -> (f32, f32) {
        (self.x_at(line, range.start), self.x_at(line, range.end))
    }

    fn byte_at(&self, line: &str, x: f32) -> usize {
        byte_at_column(line, x.max(0.) as usize, self.tab_width)
    }
}

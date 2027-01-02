//! 段の中の文字の置き方。カーソルを動かす側も描く側も、横の位置はここで求める。

use std::ops::Range;

use crate::outside::host::TextMeasure;

/// 文字の大きさと、離して置くひと続きの並び。
#[derive(Clone, Debug, PartialEq)]
pub struct Arrangement {
    /// ふつうの文字に対する割合。
    pub size: f32,
    /// 始まりの順。空なら、左端から 1 つに続く。
    pub cells: Vec<Cell>,
}

/// 離して置くひと続きの文字。次のものの始まりまで。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    /// 段の文字の中の位置。
    pub start: usize,
    pub x: f32,
}

impl Default for Arrangement {
    fn default() -> Self {
        Self { size: 1., cells: Vec::new() }
    }
}

impl Arrangement {
    /// 離して置く部分の範囲と、左端。
    pub fn parts(&self, len: usize) -> impl DoubleEndedIterator<Item = (Range<usize>, f32)> {
        let whole = self.cells.is_empty().then_some((0..len, 0.));
        let end = move |n: usize| self.cells.get(n + 1).map_or(len, |next| next.start);
        whole.into_iter().chain(self.cells.iter().enumerate().map(move |(n, c)| (c.start..end(n), c.x)))
    }

    /// カーソルを置く横位置。
    pub fn x_at(&self, text: &str, byte: usize, measure: &dyn TextMeasure) -> f32 {
        let part = self.parts(text.len()).rfind(|(at, _)| at.start <= byte);
        part.map_or(0., |(at, x)| x + self.size * measure.x_at(&text[at.clone()], byte - at.start))
    }

    /// `x` にある文字の始まりを、離して置く部分の始まりと、そこからの位置で返す。間なら、近い方の端。
    ///
    /// 部分の終わりは次の部分の始まりと同じ数になるので、1 つの数では区別できない。
    pub fn place_at(&self, text: &str, x: f32, measure: &dyn TextMeasure) -> (usize, usize) {
        let right = |(at, left): &(Range<usize>, f32)| {
            // 欄の区切りは、欄の幅に入れない
            left + self.size * measure.width(text[at.clone()].trim_end_matches('\t'))
        };
        let mut nearest: Option<(Range<usize>, f32)> = None;
        for part in self.parts(text.len()) {
            if nearest.as_ref().is_some_and(|before| x < (right(before) + part.1) / 2.) {
                break;
            }
            nearest = Some(part);
        }
        let Some((at, left)) = nearest else { return (0, 0) };
        (at.start, measure.byte_at(&text[at], ((x - left) / self.size).max(0.)))
    }

    pub fn byte_at(&self, text: &str, x: f32, measure: &dyn TextMeasure) -> usize {
        let (start, within) = self.place_at(text, x, measure);
        start + within
    }

    /// `range` の文字が占める左端と右端。
    pub fn span(&self, text: &str, range: Range<usize>, measure: &dyn TextMeasure) -> (f32, f32) {
        let ends = self.parts(text.len()).filter_map(|(at, x)| {
            let (start, end) = (range.start.max(at.start), range.end.min(at.end));
            let within = |start: usize, end: usize| start - at.start..end - at.start;
            (start < end)
                .then(|| measure.span(&text[at.clone()], within(start, end)))
                .map(|(left, right)| (x + self.size * left, x + self.size * right))
        });
        let wider = |a: (f32, f32), b: (f32, f32)| (a.0.min(b.0), a.1.max(b.1));
        let at = self.x_at(text, range.start, measure);
        ends.reduce(wider).unwrap_or((at, at))
    }

    /// 文字の右端。
    pub fn width(&self, text: &str, measure: &dyn TextMeasure) -> f32 {
        // 右から左へ書く行では、行末のカーソルは左端にある
        let last = self.parts(text.len()).next_back();
        last.map_or(0., |(at, x)| x + self.size * measure.width(&text[at]))
    }
}

//! 行に並べた文書。本文は普通の文字で、行ごとの組み方が横に付く。

use std::ops::Range;
use std::sync::Arc;

use style::Face;

use crate::{Align, Picture};

/// 普通のバッファの本文と、その見せ方。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub text: String,
    pub spans: Vec<(Range<usize>, Face)>,
    pub form: Form,
}

/// 文字と色のほかの、見せ方。段の高さはどの行も同じにする。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Form {
    /// 本文の行と同じ数。無い行は、飾りの無い行。
    pub looks: Vec<LineLook>,
    pub tables: Vec<Table>,
    pub codes: Vec<Code>,
    /// 絵と、その行。上から順。行には文字が無く、絵はそこから下へ広がる。
    pub pictures: Vec<(usize, Arc<Picture>)>,
    /// 始まりの順。
    pub links: Vec<(Range<usize>, String)>,
    /// 名前と、その行。
    pub anchors: Vec<(String, usize)>,
    /// 行と、それに当たる元の本文の行。どちらも、必ず増える。空なら、元と同じ。
    pub sources: Vec<(usize, usize)>,
}

impl Sheet {
    /// 飾りの無い文。行も、元と同じになる。
    pub fn plain(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }
}

impl Form {
    /// 終わりが `at` より後ろのリンク。リンクは重ならない。
    pub fn links_from(&self, at: usize) -> &[(Range<usize>, String)] {
        &self.links[self.links.partition_point(|(range, _)| range.end <= at)..]
    }

    /// 元の本文の `source` 行目 (端数あり) が、どの行とどの行の間の、どこ (0〜1) に当たるか。
    pub fn around(&self, source: f64) -> (usize, usize, f64) {
        if self.sources.is_empty() {
            let line = source.max(0.).floor();
            return (line as usize, line as usize + 1, source.max(0.) - line);
        }
        let next = self.sources.partition_point(|(_, from)| *from as f64 <= source);
        let Some((line, from)) = next.checked_sub(1).map(|i| self.sources[i]) else { return (0, 0, 0.) };
        match self.sources.get(next) {
            Some((after, to)) => (line, *after, (source - from as f64) / (to - from) as f64),
            None => (line, line, 0.),
        }
    }
}

/// 1 行の組み方。
#[derive(Clone, Debug, PartialEq)]
pub struct LineLook {
    pub kind: LineKind,
    /// 文字の大きさ。ふつうの文字に対する割合。
    pub size: f32,
    /// 左に空ける桁。折り返した段も、ここから始まる。
    pub indent: usize,
    /// 行の頭の、項目の印のバイト数。印は `indent` より左にはみ出し、その後ろの文字が `indent` から始まる。
    ///
    /// 印の幅は書体によって違うので、桁で数えて置くと、折り返した段とそろわない。
    pub mark: usize,
    /// 引用の縦の線を引く桁。
    pub bars: Vec<usize>,
    /// 行の下に線を引く。
    pub is_underlined: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineKind {
    #[default]
    Text,
    /// `Sheet::codes` の番号。
    Code(usize),
    /// `Sheet::tables` の番号。本文では、欄をタブで区切る。
    Row(usize),
    /// 区切りの線。文字は無い。
    Rule,
}

impl LineLook {
    pub const PLAIN: Self =
        Self { kind: LineKind::Text, size: 1., indent: 0, mark: 0, bars: Vec::new(), is_underlined: false };
}

impl Default for LineLook {
    fn default() -> Self {
        Self::PLAIN
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub columns: Vec<Column>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Column {
    pub align: Align,
    /// 折り返さずに収まる桁。
    pub width: usize,
}

/// コードのかたまり。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    pub language: String,
    pub lines: Range<usize>,
}

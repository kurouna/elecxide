//! 行の中に、本文に無い文字を差し込んで見せる。
//!
//! つないだ行の中の位置 (先頭からのバイト数) と本文の位置の対応は、ここだけが知る。

use std::borrow::Cow;
use std::ops::Range;

use style::Face;
use text::Text;

/// 行の中に見せる文字。改行を含まない。
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Inline {
    /// 差し込む本文の位置。
    pub at: usize,
    /// `at` から後の、代わりに隠す本文のバイト数。行をまたがない。
    pub over: usize,
    pub text: String,
    /// `text` の中の色。
    pub spans: Vec<(Range<usize>, Face)>,
    /// 打っている途中の文字なら、カーソルを `text` のどこに見せるか。
    pub caret: Option<usize>,
}

/// つないだ行のひと続き。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    /// 本文の範囲。
    Text(Range<usize>),
    /// 何番目の差し込みの、どこか。
    Inline(usize, Range<usize>),
}

/// 差し込みをつないだ 1 行。
#[derive(Clone, Copy)]
pub(crate) struct Line<'a> {
    pub text: &'a Text,
    /// 本文の中の範囲。
    pub start: usize,
    pub end: usize,
    /// この行にある差し込み。位置の順。
    pub inlines: &'a [Inline],
}

impl Line<'_> {
    pub fn len(self) -> usize {
        let end = self.end - self.start + self.inlines.iter().map(|i| i.text.len()).sum::<usize>();
        end - self.inlines.iter().map(|i| i.over).sum::<usize>()
    }

    /// 本文の位置を、つないだ行の中の位置にする。そこに差し込みがあれば、その前。隠れた所なら、差し込みの終わり。
    pub fn before(self, at: usize) -> usize {
        let earlier = || self.inlines.iter().take_while(|i| i.at < at);
        let hidden = earlier().map(|i| i.over.min(at - i.at)).sum::<usize>();
        at - self.start - hidden + earlier().map(|i| i.text.len()).sum::<usize>()
    }

    /// 本文の位置の、差し込みの長さ。
    pub fn inserted(self, at: usize) -> usize {
        self.inlines.iter().filter(|i| i.at == at).map(|i| i.text.len()).sum()
    }

    /// カーソルを見せる位置。
    pub fn caret(self, at: usize) -> usize {
        self.before(at) + self.inlines.iter().find(|i| i.at == at).and_then(|i| i.caret).unwrap_or(0)
    }

    /// つないだ行の中の位置を、本文の位置にする。差し込みの中なら、差し込んだ所。
    pub fn to_text(self, joined: usize) -> usize {
        // つないだ行での位置と、本文での位置
        let (mut before, mut at) = (0, self.start);
        for inline in self.inlines {
            let start = before + inline.at - at;
            if joined < start {
                break;
            }
            if joined < start + inline.text.len() {
                return inline.at;
            }
            (before, at) = (start + inline.text.len(), inline.at + inline.over);
        }
        at + joined - before
    }

    /// `range` を、本文と差し込みに分けて順に返す。
    pub fn pieces(self, range: Range<usize>) -> Vec<Piece> {
        let mut pieces = Vec::new();
        // つないだ行での位置と、本文での位置
        let (mut joined, mut at) = (0, self.start);
        let mut push = |joined: usize, len: usize, piece: &dyn Fn(Range<usize>) -> Piece| {
            let (from, to) = (range.start.max(joined), range.end.min(joined + len));
            if from < to {
                pieces.push(piece(from - joined..to - joined));
            }
        };
        for (n, inline) in self.inlines.iter().enumerate() {
            push(joined, inline.at - at, &|r| Piece::Text(at + r.start..at + r.end));
            joined += inline.at - at;
            at = inline.at + inline.over;
            push(joined, inline.text.len(), &|r| Piece::Inline(n, r));
            joined += inline.text.len();
        }
        push(joined, self.end - at, &|r| Piece::Text(at + r.start..at + r.end));
        pieces
    }

    pub fn slice(&self, range: Range<usize>) -> Cow<'_, str> {
        if self.inlines.is_empty() {
            return self.text.slice(self.start + range.start..self.start + range.end);
        }
        let part = |piece| match piece {
            Piece::Text(range) => self.text.slice(range),
            Piece::Inline(n, range) => Cow::from(&self.inlines[n].text[range]),
        };
        self.pieces(range).into_iter().map(part).collect::<String>().into()
    }

    /// 文字の途中なら、その前か後ろの切れ目にする。
    pub fn floor(self, joined: usize) -> usize {
        self.boundary(joined, |s, at| s.floor_char_boundary(at), Text::floor)
    }

    pub fn ceil(self, joined: usize) -> usize {
        self.boundary(joined, |s, at| s.ceil_char_boundary(at), Text::ceil)
    }

    fn boundary(
        self,
        joined: usize,
        inserted: fn(&str, usize) -> usize,
        in_text: fn(&Text, usize) -> usize,
    ) -> usize {
        if joined >= self.len() {
            return self.len();
        }
        let at = self.to_text(joined);
        let mut within = joined - self.before(at);
        if within == 0 {
            let rounded = in_text(self.text, at);
            // 前へ丸めたなら、丸めた所にある差し込みよりは後ろ
            return self.before(rounded) + if rounded < at { self.inserted(rounded) } else { 0 };
        }
        for inline in self.inlines.iter().filter(|i| i.at == at) {
            if within < inline.text.len() {
                return joined - within + inserted(&inline.text, within);
            }
            within -= inline.text.len();
        }
        joined
    }
}

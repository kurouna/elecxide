//! 訳す単位への区切り。
//!
//! 空行で区切ったまとまりごとに訳す。長い入力で訳し落とさないためと、進み具合を見せるため。

use std::ops::Range;

use crate::{Language, SENTENCES};

/// 区切ったもの。すべてつなぐと、元の文に戻る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    /// そのまま残す空白。
    Keep(&'a str),
    /// 長いまとまりを文で分けた、切れ目の空白。
    Join(&'a str),
    /// 訳すもの。前後に空白は無い。
    Translate(&'a str),
}

impl<'a> Piece<'a> {
    pub fn text(&self) -> &'a str {
        let (Self::Keep(text) | Self::Join(text) | Self::Translate(text)) = self;
        text
    }
}

/// `text` を、`limit` 文字までの片に分ける。
pub fn pieces(text: &str, limit: usize) -> Vec<Piece<'_>> {
    let (mut out, mut end) = (Vec::new(), 0);
    for block in blocks(text) {
        let parts = split(text, block, limit.max(1));
        for (i, part) in parts.iter().enumerate() {
            let gap = &text[end..part.start];
            if i > 0 {
                // 空白が無くても置く。日本語から英語へ訳すと、元には無い空白が要る
                out.push(Piece::Join(gap));
            } else if !gap.is_empty() {
                out.push(Piece::Keep(gap));
            }
            out.push(Piece::Translate(&text[part.clone()]));
            end = part.end;
        }
    }
    if end < text.len() {
        out.push(Piece::Keep(&text[end..]));
    }
    out
}

/// 空白だけの行で区切ったまとまり。前後の空白は含まない。
fn blocks(text: &str) -> Vec<Range<usize>> {
    let (mut out, mut open, mut at) = (Vec::new(), None::<Range<usize>>, 0);
    for line in text.split_inclusive('\n') {
        match trimmed(line) {
            Some(core) => {
                let core = at + core.start..at + core.end;
                open = Some(open.map_or(core.start, |o| o.start)..core.end);
            }
            None => out.extend(open.take()),
        }
        at += line.len();
    }
    out.extend(open);
    out
}

/// 前後の空白を除いた範囲。空白だけなら `None`。
fn trimmed(text: &str) -> Option<Range<usize>> {
    let start = text.len() - text.trim_start().len();
    let end = text.trim_end().len();
    (start < end).then_some(start..end)
}

/// 長ければ、なるべく文の切れ目で分ける。1 つの文が長すぎれば、その中で切る。
fn split(text: &str, block: Range<usize>, limit: usize) -> Vec<Range<usize>> {
    let core = &text[block.clone()];
    if core.chars().count() <= limit {
        return vec![block];
    }
    let (mut parts, mut start, mut chars) = (Vec::new(), 0, 0);
    let ends: Vec<_> = SENTENCES.segment_str(core).collect();
    for sentence in ends.windows(2).map(|w| w[0]..w[1]) {
        let len = core[sentence.clone()].chars().count();
        if chars + len > limit {
            parts.push(start..sentence.start);
            (start, chars) = (sentence.start, 0);
        }
        if len > limit {
            let cuts = core[sentence.clone()].char_indices().step_by(limit).map(|(i, _)| sentence.start + i);
            let cuts: Vec<_> = cuts.chain([sentence.end]).collect();
            parts.extend(cuts.windows(2).map(|w| w[0]..w[1]));
            start = sentence.end;
        } else {
            chars += len;
        }
    }
    parts.push(start..core.len());
    // 空白だけの片は、隣との切れ目に入る
    let on_text = |part: Range<usize>| {
        let inner = trimmed(&core[part.clone()])?;
        let from = block.start + part.start;
        Some(from + inner.start..from + inner.end)
    };
    parts.into_iter().filter_map(on_text).collect()
}

/// 切れ目 `gap` を、訳先に合わせたもの。
pub(crate) fn joint<'a>(gap: &'a str, target: &Language) -> &'a str {
    match gap {
        gap if gap.contains('\n') => gap,
        _ if target.is_spaced() => " ",
        _ => "",
    }
}

//! 本文の 1 行を、描ける文字だけの列に直す。タブは次の桁まで空け、制御文字は目に見える記号にする。

use std::borrow::Cow;

/// 描く文字列と、元の位置との対応。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Glyphs<'a> {
    pub text: Cow<'a, str>,
    /// 置き換えた文字の後の、(元の位置, 描く文字列の位置)。間はそのまま平行に対応する。
    anchors: Vec<(usize, usize)>,
}

/// 制御文字 0x00〜0x1F を表す記号の始まり (␀)。
const CONTROL_PICTURES: u32 = 0x2400;

impl<'a> Glyphs<'a> {
    pub fn new(line: &'a str, tab_width: usize) -> Self {
        if !line.bytes().any(|b| b < 0x20) {
            return Self { text: line.into(), anchors: Vec::new() };
        }
        let mut text = String::with_capacity(line.len() * 2);
        let mut anchors = Vec::new();
        let mut column = 0;
        for (at, c) in line.char_indices() {
            let width = text_width(c, column, tab_width);
            match c {
                '\t' => text.extend(std::iter::repeat_n(' ', width)),
                c if c < ' ' => text.push(char::from_u32(CONTROL_PICTURES + u32::from(c)).unwrap_or('?')),
                c => {
                    text.push(c);
                    column += width;
                    continue;
                }
            }
            column += width;
            anchors.push((at + 1, text.len()));
        }
        Self { text: text.into(), anchors }
    }

    /// 元の位置 → 描く文字列の位置。
    pub fn to_shown(&self, at: usize) -> usize {
        let n = self.anchors.partition_point(|(from, _)| *from <= at);
        match n.checked_sub(1).map(|i| self.anchors[i]) {
            Some((from, shown)) => shown + (at - from),
            None => at,
        }
    }

    /// 描く文字列の位置 → 元の位置。置き換えた文字の途中は、その文字の始まり。
    pub fn to_source(&self, shown: usize) -> usize {
        let n = self.anchors.partition_point(|(_, to)| *to <= shown);
        let (from, to) = n.checked_sub(1).map_or((0, 0), |i| self.anchors[i]);
        let at = from + (shown - to);
        match self.anchors.get(n) {
            Some((next, _)) => at.min(next - 1),
            None => at,
        }
    }
}

fn text_width(c: char, column: usize, tab_width: usize) -> usize {
    editor::char_width(c, column, tab_width)
}

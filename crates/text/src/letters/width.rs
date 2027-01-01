//! 表示幅。半角 1・全角 2 の桁で数える (幅のあいまいな文字は全角)。

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthChar;

use crate::Text;

/// `column` の位置に置いたときの幅。タブは次のタブ位置まで。
pub fn char_width(c: char, column: usize, tab_width: usize) -> usize {
    let tab = tab_width.max(1);
    if c == '\t' { tab - column % tab } else { c.width_cjk().unwrap_or(0) }
}

pub fn display_width(s: &str, tab_width: usize) -> usize {
    advanced(s, 0, tab_width)
}

/// 行の中のバイト位置から桁へ。
pub fn column_at_byte(line: &str, byte: usize, tab_width: usize) -> usize {
    display_width(&line[..line.floor_char_boundary(byte)], tab_width)
}

/// `column` から `s` を置いた後の桁。
fn advanced(s: &str, column: usize, tab_width: usize) -> usize {
    s.chars().fold(column, |column, c| column + char_width(c, column, tab_width))
}

/// `column` から `s` を置き、`target` を越えずに進める所と、そこの桁。見た目の 1 文字の途中では止まらない。
///
/// `is_cut` なら、`s` の終わりの 1 文字は後ろに続くかもしれないので、手前で止まる。
fn walk(s: &str, column: usize, target: usize, tab_width: usize, is_cut: bool) -> (usize, usize) {
    let (mut at, mut column) = (0, column);
    // 英数字の並びでは、切れ目を調べるまでもない
    let is_plain = |at: usize| s.as_bytes()[at..].iter().take(2).all(u8::is_ascii);
    let mut others = None;
    while at < s.len() {
        let end = if is_plain(at) {
            others = None;
            at + 1
        } else {
            at + others.get_or_insert_with(|| s[at..].graphemes(true)).next().map_or(1, str::len)
        };
        let after = advanced(&s[at..end], column, tab_width);
        if after > target || (is_cut && end == s.len()) {
            break;
        }
        (at, column) = (end, after);
    }
    (at, column)
}

/// 桁から行の中のバイト位置へ。全角の字や、いくつもの文字で 1 つに見えるものの途中は、その先頭。行より右は行末。
pub fn byte_at_column(line: &str, target: usize, tab_width: usize) -> usize {
    walk(line, 0, target, tab_width, false).0
}

impl Text {
    /// 行の中で `column` にある位置と、そこの実際の桁。必要な所までしか読まないので、長い行でもよい。
    pub fn at_column(&self, line: usize, column: usize, tab_width: usize) -> (usize, usize) {
        /// 一度に読む量。
        const READ: usize = 4096;
        let range = self.line_range(line);
        let (mut at, mut reached, mut read) = (range.start, 0, READ);
        loop {
            let end = self.floor(range.end.min(at + read));
            let (len, next) = walk(&self.slice(at..end), reached, column, tab_width, end < range.end);
            (at, reached) = (at + len, next);
            // 終わりの 1 文字だけを残して止まったのでなければ、着いている
            if end == range.end || self.next_grapheme(at).is_none_or(|next| next < end) {
                return (at, reached);
            }
            // 1 文字がとても長い
            read = if len == 0 { read * 2 } else { READ };
        }
    }
}

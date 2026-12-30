//! 表示幅。半角 1・全角 2 の桁で数える (幅のあいまいな文字は全角)。

use unicode_width::UnicodeWidthChar;

/// `column` の位置に置いたときの幅。タブは次のタブ位置まで。
pub fn char_width(c: char, column: usize, tab_width: usize) -> usize {
    let tab = tab_width.max(1);
    if c == '\t' { tab - column % tab } else { c.width_cjk().unwrap_or(0) }
}

pub fn display_width(s: &str, tab_width: usize) -> usize {
    s.chars().fold(0, |column, c| column + char_width(c, column, tab_width))
}

/// 行の中のバイト位置から桁へ。
pub fn column_at_byte(line: &str, byte: usize, tab_width: usize) -> usize {
    display_width(&line[..line.floor_char_boundary(byte)], tab_width)
}

/// 桁から行の中のバイト位置へ。全角文字の途中はその文字の先頭、行より右は行末。
pub fn byte_at_column(line: &str, target: usize, tab_width: usize) -> usize {
    let mut column = 0;
    for (at, c) in line.char_indices() {
        let width = char_width(c, column, tab_width);
        if column + width > target {
            return at;
        }
        column += width;
    }
    line.len()
}

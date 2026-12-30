//! OS の IME に見せる 1 段の文字と、その中の位置。IME は位置を UTF-16 の数で言う。

use std::ops::Range;

use editor::Preedit;

pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// UTF-16 の位置をバイトの位置に直す。文字の途中なら、その文字の始まり。
pub fn byte_of(s: &str, utf16: usize) -> usize {
    let mut units = 0;
    let end = s.char_indices().find(|(_, c)| {
        units += c.len_utf16();
        units > utf16
    });
    end.map_or(s.len(), |(at, _)| at)
}

/// カーソルのある段の中の、変換中の範囲。無ければカーソルの位置だけ。
///
/// 折り返して前後の段にまたがっていれば、この段にある分だけ。
pub fn marked(row: &str, cursor: usize, preedit: &Preedit) -> Range<usize> {
    // 変換の対象があるとき、カーソルは対象の頭に出している
    let before = preedit.target.as_ref().map_or(preedit.text.len(), |target| target.start);
    let end = cursor.saturating_add(preedit.text.len() - before.min(preedit.text.len()));
    row.floor_char_boundary(cursor.saturating_sub(before))..row.floor_char_boundary(end)
}

//! `text` のテスト。elecxzy から採ったケースは、各ファイルの冒頭に元のファイル名を書く。
#![allow(clippy::unwrap_used)]

mod boundary;
mod change_log;
mod difference;
mod newline;
mod patch;
mod piece_tree;
mod search;
mod sentence;
mod width;
mod word;
mod wrap;

#[test]
fn a_grapheme_is_found_from_any_place_in_it() {
    let s = "a👨‍👩‍👧e\u{301}\r\nz";
    let whole: Vec<_> = unicode_segmentation::UnicodeSegmentation::grapheme_indices(s, true).collect();
    for (start, grapheme) in whole {
        for at in start..start + grapheme.len() {
            // 改行は、組む行の中には無い
            if grapheme != "\r\n" {
                assert_eq!(text::grapheme_start(s, at), start, "{at}");
            }
        }
        if grapheme != "\r\n" {
            assert_eq!(text::grapheme_end(s, start), start + grapheme.len(), "{start}");
        }
    }
    assert_eq!((text::grapheme_start(s, s.len()), text::grapheme_end(s, s.len())), (s.len(), s.len()));
}

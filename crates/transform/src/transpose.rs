//! 隣り合う文や段落の入れ替え。

use std::ops::Range;

use text::Text;

use crate::{Edits, is_blank_line, paragraph_around, paragraph_before};

/// `first` と `second` の中身を入れ替える。間の文字は残す。
fn swap(text: &Text, first: Range<usize>, second: Range<usize>) -> Edits {
    let (a, b) = (text.slice(first.clone()).into_owned(), text.slice(second.clone()).into_owned());
    vec![(first, b), (second, a)]
}

/// カーソルの後ろの文を、その前の文と入れ替える。入れ替えた 2 つの終わりも返す。
pub fn transpose_sentences(text: &Text, at: usize) -> Option<(Edits, usize)> {
    let end = text.next_sentence_end(at);
    let start = text.prev_sentence_start(end);
    // 本文の最後の文には、後ろの空白が付いてくる
    let end = start + text.slice(start..end).trim_end().len();
    let before = text.prev_sentence_start(start);
    let before_end = text.next_sentence_end(before).min(start);
    let before_end = before + text.slice(before..before_end).trim_end().len();
    (before < before_end && start < end).then(|| (swap(text, before..before_end, start..end), end))
}

/// カーソルのある段落 (空行の上なら、その前の段落) を、1 つ前の段落と入れ替える。
pub fn transpose_paragraphs(text: &Text, at: usize) -> Option<(Edits, usize)> {
    let line = (0..=text.line_of(at)).rev().find(|l| !is_blank_line(text, *l))?;
    let second = paragraph_around(text, line)?;
    let first = paragraph_before(text, second.start)?;
    let bytes = |lines: Range<usize>| text.line_start(lines.start)..text.line_range(lines.end - 1).end;
    let end = bytes(second.clone()).end;
    Some((swap(text, bytes(first), bytes(second)), end))
}

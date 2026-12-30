//! 段落。空白だけの行 (全角の空白を含む) で区切られた行の並び。

use std::ops::Range;

use text::Text;

pub fn is_blank_line(text: &Text, line: usize) -> bool {
    text.chunks(text.line_range(line)).all(|s| s.chars().all(char::is_whitespace))
}

/// `line` を含む段落の行。空行の上なら `None`。
pub fn paragraph_around(text: &Text, line: usize) -> Option<Range<usize>> {
    if is_blank_line(text, line) {
        return None;
    }
    let start = (0..line).rev().find(|l| is_blank_line(text, *l)).map_or(0, |l| l + 1);
    let end = (line + 1..text.line_count()).find(|l| is_blank_line(text, *l)).unwrap_or(text.line_count());
    Some(start..end)
}

/// `line` より上で終わる、いちばん近い段落の行。
pub fn paragraph_before(text: &Text, line: usize) -> Option<Range<usize>> {
    let last = (0..line).rev().find(|l| !is_blank_line(text, *l))?;
    paragraph_around(text, last)
}

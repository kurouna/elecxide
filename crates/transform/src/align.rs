use std::ops::Range;

use text::{Pattern, Text, display_width};

use crate::Edits;

/// 揃えた桁の手前に、必ず空ける桁。
const SPACING: usize = 1;

/// 各行の最初の一致が同じ桁に来るよう、その前の空白を詰め替える。返すのは編集と、揃えた行の数。
///
/// 一致がどれも行頭にあるときは、本文が右へ動くだけなので何もしない。
pub fn align(text: &Text, lines: Range<usize>, pattern: &Pattern, tab_width: usize) -> (Edits, usize) {
    let mut places = Vec::new();
    for line in lines {
        let start = text.line_start(line);
        let source = text.line(line);
        let Some(m) = pattern.matches_in(&source).next().filter(|m| !m.is_empty()) else { continue };
        let before = source[..m.start].trim_end_matches([' ', '\t']);
        places.push((start + before.len()..start + m.start, display_width(before, tab_width)));
    }
    let widest = places.iter().map(|(_, width)| *width).max().unwrap_or(0);
    if widest == 0 {
        return (Edits::new(), 0);
    }
    let count = places.len();
    let padded = places.into_iter().map(|(gap, width)| (gap, " ".repeat(widest + SPACING - width)));
    (padded.filter(|(gap, with)| text.slice(gap.clone()) != *with).collect(), count)
}

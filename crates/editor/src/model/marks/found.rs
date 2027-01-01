//! 一覧に並べた行が、いまどこにあるか。

use std::ops::Range;
use std::rc::Rc;

use constants::search::NEARBY;
use text::Text;

/// 見つけたときの行。
#[derive(Debug, PartialEq)]
pub(crate) struct FoundLine {
    pub line: usize,
    pub text: String,
    /// `text` は行の頭だけ。
    pub is_cut: bool,
}

/// 並べた行の、今の場所。上に行が増えたり減ったりしていても、順を保って近くを探す。見つからない行の数も返す。
pub(crate) fn locate(text: &Text, lines: &[Rc<FoundLine>]) -> (Vec<Range<usize>>, usize) {
    let mut places = Vec::new();
    // 次に探し始める行と、ここまでのずれ
    let (mut next, mut shift, mut lost) = (0, 0, 0);
    for found in lines {
        let is_same = |line: &usize| {
            let at = text.line_range(*line);
            let has_length =
                if found.is_cut { at.len() > found.text.len() } else { at.len() == found.text.len() };
            has_length && text.slice(at.start..text.floor(at.start + found.text.len())) == found.text
        };
        let expected = found.line.saturating_add_signed(shift);
        let near = (0..=NEARBY).flat_map(|d| [expected.checked_sub(d), expected.checked_add(d)]).flatten();
        let mut near = near.filter(|line| (next..text.line_count()).contains(line));
        match near.find(is_same) {
            Some(line) => {
                places.push(text.line_range(line));
                (next, shift) = (line + 1, line as isize - found.line as isize);
            }
            None => lost += 1,
        }
    }
    (places, lost)
}

//! ファイルの書き換えを、消した行と足した行の並びにする。

use std::ops::Range;

use compare::{Options, hunks, lines};
use constants::agent::DIFF_CONTEXT;
use style::Face;

use crate::Change;

/// 行の並びと、その色。
#[derive(Default)]
pub struct Shown {
    pub text: String,
    pub spans: Vec<(Range<usize>, Face)>,
    /// 見せなかった行の数。
    pub hidden: usize,
}

/// `most` 行まで見せる。
pub fn show(change: &Change, most: usize) -> Shown {
    let [old, new] = [change.old.as_deref().unwrap_or_default(), &change.new];
    let (old, new) = (lines(old), lines(new));
    let mut all: Vec<(&str, &str, Option<Face>)> = Vec::new();
    let mut last = 0;
    for hunk in hunks(&old, &new, Options::default()) {
        let start = hunk.new.start.saturating_sub(DIFF_CONTEXT).max(last);
        // 前の所と離れていれば、間を省いたと分かるようにする
        if start > last && last > 0 {
            all.push(("", "⋯", None));
        }
        all.extend(new[start..hunk.new.start].iter().map(|line| ("  ", *line, None)));
        all.extend(old[hunk.old].iter().map(|line| ("- ", *line, Some(Face::Removed))));
        all.extend(new[hunk.new.clone()].iter().map(|line| ("+ ", *line, Some(Face::Added))));
        last = (hunk.new.end + DIFF_CONTEXT).min(new.len());
        all.extend(new[hunk.new.end..last].iter().map(|line| ("  ", *line, None)));
    }
    let mut shown = Shown { hidden: all.len().saturating_sub(most), ..Shown::default() };
    for (i, (mark, line, face)) in all.into_iter().take(most).enumerate() {
        if i > 0 {
            shown.text.push('\n');
        }
        let start = shown.text.len();
        shown.text.push_str(mark);
        shown.text.push_str(line.trim_end_matches('\r'));
        shown.spans.extend(face.map(|face| (start..shown.text.len(), face)));
    }
    shown
}

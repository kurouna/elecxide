//! ファイルの書き換えを、消した行と足した行の並びにする。

use std::ops::Range;
use std::path::PathBuf;

use compare::{Options, hunks, lines};
use constants::agent::{DIFF_CONTEXT, LINE_CHARS, OPEN_LINES};
use style::Face;

use crate::visible::visible;

/// ファイルの書き換え。違う所だけを持つので、大きなファイルでも会話は太らない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub path: PathBuf,
    shown: Shown,
}

/// 行の並びと、その色。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub text: String,
    pub spans: Vec<(Range<usize>, Face)>,
    /// 見せなかった行の数。
    pub hidden: usize,
}

impl Change {
    /// `old` が無ければ、新しいファイル。
    pub fn new(path: impl Into<PathBuf>, old: Option<&str>, new: &str) -> Self {
        Self { path: path.into(), shown: difference(old.unwrap_or_default(), new) }
    }

    /// 前と同じ中身を書く。
    pub(crate) fn is_same(&self) -> bool {
        self.shown.text.is_empty()
    }

    /// `most` 行まで。
    pub(crate) fn head(&self, most: usize) -> Shown {
        let all = &self.shown;
        let Some((end, _)) = all.text.match_indices('\n').nth(most.saturating_sub(1)) else {
            return all.clone();
        };
        let hidden = all.hidden + all.text[end + 1..].split('\n').count();
        let spans = all.spans.iter().filter(|(at, _)| at.end <= end).cloned().collect();
        Shown { text: all.text[..end].to_owned(), spans, hidden }
    }
}

fn difference(old: &str, new: &str) -> Shown {
    let (old, new) = (lines(old), lines(new));
    let mut all: Vec<(&str, &str, Option<Face>)> = Vec::new();
    let mut last = 0;
    let mut hunks = hunks(&old, &new, Options::default()).into_iter().peekable();
    while let Some(hunk) = hunks.next() {
        let start = hunk.new.start.saturating_sub(DIFF_CONTEXT).max(last);
        // 前の所と離れていれば、間を省いたと分かるようにする
        if start > last && last > 0 {
            all.push(("", "⋯", None));
        }
        all.extend(new[start..hunk.new.start].iter().map(|line| ("  ", *line, None)));
        all.extend(old[hunk.old].iter().map(|line| ("- ", *line, Some(Face::Removed))));
        all.extend(new[hunk.new.clone()].iter().map(|line| ("+ ", *line, Some(Face::Added))));
        // 次の変わった所は、変わったものとして見せる
        let next = hunks.peek().map_or(new.len(), |next| next.new.start);
        last = (hunk.new.end + DIFF_CONTEXT).min(next);
        all.extend(new[hunk.new.end..last].iter().map(|line| ("  ", *line, None)));
    }
    let mut shown = Shown { hidden: all.len().saturating_sub(OPEN_LINES), ..Shown::default() };
    for (i, (mark, line, face)) in all.into_iter().take(OPEN_LINES).enumerate() {
        if i > 0 {
            shown.text.push('\n');
        }
        let start = shown.text.len();
        shown.text.push_str(mark);
        shown.text.push_str(&visible(&cut(line.trim_end_matches('\r'))));
        shown.spans.extend(face.map(|face| (start..shown.text.len(), face)));
    }
    shown
}

/// 1 行に詰めたファイルでは、1 行が何 MB にもなる。
pub(crate) fn cut(line: &str) -> std::borrow::Cow<'_, str> {
    match line.char_indices().nth(LINE_CHARS) {
        Some((end, _)) => format!("{}… ({} bytes more)", &line[..end], line.len() - end).into(),
        None => line.into(),
    }
}

//! ファイルの書き換えを、消した行と足した行の並びにする。

use std::borrow::Cow;
use std::ops::Range;
use std::path::PathBuf;

use compare::{Options, hunks, lines};
use constants::agent::{DIFF_CONTEXT, LINE_CHARS};
use style::Face;

use crate::visible::visible;

/// ファイルの書き換え。違う所だけを持つので、大きなファイルでも会話は太らない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub path: PathBuf,
    /// 消した行と足した行と、その前後。
    lines: Vec<(String, Option<Face>)>,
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
        Self { path: path.into(), lines: difference(old.unwrap_or_default(), new) }
    }

    /// 前と同じ中身を書く。
    pub(crate) fn is_same(&self) -> bool {
        self.lines.is_empty()
    }

    /// 省かずに、すべて。
    pub(crate) fn whole(&self) -> Shown {
        self.shown(self.lines.len(), |line| line.into())
    }

    /// `most` 行まで。長い行は切る。
    pub(crate) fn head(&self, most: usize) -> Shown {
        self.shown(most, cut)
    }

    fn shown(&self, most: usize, cut: fn(&str) -> Cow<'_, str>) -> Shown {
        let mut shown = Shown { hidden: self.lines.len().saturating_sub(most), ..Shown::default() };
        for (i, (line, face)) in self.lines.iter().take(most).enumerate() {
            if i > 0 {
                shown.text.push('\n');
            }
            let start = shown.text.len();
            shown.text.push_str(&cut(line));
            shown.spans.extend(face.map(|face| (start..shown.text.len(), face)));
        }
        shown
    }
}

fn difference(old: &str, new: &str) -> Vec<(String, Option<Face>)> {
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
    let whole = |(mark, line, face): (&str, &str, _)| {
        (format!("{mark}{}", visible(line.trim_end_matches('\r'))), face)
    };
    all.into_iter().map(whole).collect()
}

/// 1 行に詰めたファイルでは、1 行が何 MB にもなる。
pub(crate) fn cut(line: &str) -> Cow<'_, str> {
    match line.char_indices().nth(LINE_CHARS) {
        Some((end, _)) => format!("{}… ({} bytes more)", &line[..end], line.len() - end).into(),
        None => line.into(),
    }
}

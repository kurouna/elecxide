//! grep の結果を、ファイルをまたいで置き換える途中の状態と、並べた行の今の場所。

use std::collections::VecDeque;
use std::ops::Range;
use std::path::PathBuf;

use constants::search::NEARBY;
use text::{Pattern, Text};

use crate::event::FileMatches;
use crate::model::buffer::BufferId;
use crate::model::marks::Span;
use crate::search::replace::{Asked, Template};

/// 一致のあったファイル。
#[derive(Clone, Debug)]
pub(crate) struct Found {
    pub path: PathBuf,
    /// 探したフォルダからのパス。
    pub name: String,
    pub lines: Vec<FoundLine>,
}

#[derive(Clone, Debug)]
pub(crate) struct FoundLine {
    pub line: usize,
    pub text: String,
    /// `text` は行の頭だけ。
    pub is_cut: bool,
}

impl From<FileMatches> for Found {
    fn from(file: FileMatches) -> Self {
        let line = |l: crate::event::MatchedLine| FoundLine { line: l.line, text: l.text, is_cut: l.is_cut };
        Self { path: file.path, name: file.name, lines: file.lines.into_iter().map(line).collect() }
    }
}

/// 置き換えの途中。
#[derive(Debug)]
pub(crate) struct Sweep {
    pub pattern: Pattern,
    pub template: Template,
    /// まだ見ていないファイル。
    pub files: VecDeque<Found>,
    /// 今のファイルと、その残りの一致。
    pub file: Option<(BufferId, String)>,
    pub hits: VecDeque<(Span, Asked)>,
    /// 今のファイルを、もう画面に出した。
    pub is_shown: bool,
    /// 残りのファイルも尋ねない。
    pub is_all: bool,
    pub replaced: usize,
    pub touched: Vec<BufferId>,
    pub changed: usize,
    pub read_only: usize,
    pub missing: usize,
    pub unreadable: usize,
}

/// 並べた行の、今の場所。上に行が増えたり減ったりしていても、順を保って近くを探す。見つからない行の数も返す。
pub(crate) fn locate(text: &Text, lines: &[FoundLine]) -> (Vec<Range<usize>>, usize) {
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

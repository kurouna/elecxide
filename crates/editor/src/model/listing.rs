//! 作って見せるバッファ (`*Occur*` など) の、行ごとの行き先。

use std::ops::Range;
use std::path::PathBuf;

use crate::model::buffer::BufferId;
use crate::model::marker::Marker;
use crate::outside::files::Spot;
use style::Face;

/// 行を選んだときに起こること。
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Target {
    Place {
        buffer: BufferId,
        at: Marker,
    },
    Buffer(BufferId),
    /// まだ開いていないかもしれないファイル。
    File {
        path: PathBuf,
        spot: Option<Spot>,
    },
    /// `buffer` のペインでコマンドを実行する。
    Command {
        name: &'static str,
        buffer: BufferId,
    },
    /// 本文のペインで、引数を付けてコマンドを実行する。
    Run {
        name: &'static str,
        arg: String,
    },
}

#[derive(Debug)]
pub(crate) struct Listing {
    /// `next-error` で順に訪ねるもの。
    pub is_results: bool,
    /// 行き先のある行と、その行き先。上から順。
    items: Vec<(usize, Target)>,
    /// 最後に訪ねた項目。
    pub current: Option<usize>,
}

impl Listing {
    /// `line` の行から続く項目を足す。
    pub fn extend(&mut self, line: usize, page: Page) {
        self.items.extend(page.items.into_iter().map(|(l, target)| (line + l, target)));
    }
}

impl Listing {
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn get(&self, index: usize) -> Option<(usize, &Target)> {
        self.items.get(index).map(|(line, target)| (*line, target))
    }

    /// その行の項目。無ければ、次の項目を `Err` で返す。
    pub fn near(&self, line: usize) -> Result<usize, usize> {
        self.items.binary_search_by_key(&line, |(l, _)| *l)
    }

    pub fn at_line(&self, line: usize) -> Option<usize> {
        self.near(line).ok()
    }

    /// 同じ行き先の行。
    pub fn line_of(&self, target: &Target) -> Option<usize> {
        self.items.iter().find(|(_, t)| t == target).map(|(line, _)| *line)
    }

    /// 今の行を示すための、最後に訪ねた行。
    pub fn current_line(&self) -> Option<usize> {
        self.get(self.current?).map(|(line, _)| line)
    }
}

/// 組み立て中の一覧。
#[derive(Debug, Default)]
pub(crate) struct Page {
    pub text: String,
    pub spans: Vec<(Range<usize>, Face)>,
    lines: usize,
    items: Vec<(usize, Target)>,
    is_results: bool,
}

impl Page {
    /// `next-error` で順に訪ねる一覧。
    pub fn results() -> Self {
        Self { is_results: true, ..Self::default() }
    }

    /// 1 行足す。`spans` は行の中の位置。
    pub fn line(
        &mut self,
        line: &str,
        spans: impl IntoIterator<Item = (Range<usize>, Face)>,
        target: Option<Target>,
    ) {
        if self.lines > 0 {
            self.text.push('\n');
        }
        let start = self.text.len();
        self.spans.extend(spans.into_iter().map(|(r, face)| (start + r.start..start + r.end, face)));
        self.items.extend(target.map(|t| (self.lines, t)));
        self.text.push_str(line);
        self.lines += 1;
    }

    /// 1 行も無ければ、そのことを書く。
    pub fn or_note(mut self, note: &str) -> Self {
        if self.is_empty() {
            self.line(note, [(0..note.len(), Face::Comment)], None);
        }
        self
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// 1 行も無い。
    pub fn is_empty(&self) -> bool {
        self.lines == 0
    }

    pub fn finish(self) -> (String, Vec<(Range<usize>, Face)>, Listing) {
        (self.text, self.spans, Listing { is_results: self.is_results, items: self.items, current: None })
    }
}

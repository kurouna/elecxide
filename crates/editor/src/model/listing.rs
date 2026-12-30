//! 作って見せるバッファ (`*Occur*` など) の、行ごとの行き先。

use std::ops::Range;

use crate::display::face::Face;
use crate::input::keymap::Layer;
use crate::model::buffer::BufferId;
use crate::model::marker::Marker;

/// 行を選んだときに起こること。
#[derive(Clone, Debug)]
pub(crate) enum Target {
    Place {
        buffer: BufferId,
        at: Marker,
    },
    Buffer(BufferId),
    /// `buffer` のペインでコマンドを実行する。
    Command {
        name: &'static str,
        buffer: BufferId,
    },
}

#[derive(Debug)]
pub(crate) struct Listing {
    /// このバッファだけのキー。
    pub layer: Layer,
    /// 行き先のある行と、その行き先。上から順。
    items: Vec<(usize, Target)>,
    /// 最後に訪ねた項目。
    pub current: Option<usize>,
}

impl Listing {
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn get(&self, index: usize) -> Option<(usize, &Target)> {
        self.items.get(index).map(|(line, target)| (*line, target))
    }

    /// その行の項目。
    pub fn at_line(&self, line: usize) -> Option<usize> {
        self.items.binary_search_by_key(&line, |(l, _)| *l).ok()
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
}

impl Page {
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

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn finish(self, layer: Layer) -> (String, Vec<(Range<usize>, Face)>, Listing) {
        (self.text, self.spans, Listing { layer, items: self.items, current: None })
    }
}

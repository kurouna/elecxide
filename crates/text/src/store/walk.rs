//! 前から順に並んだ位置の、行と桁。

use crate::{LineCol, Text};

/// 前の位置の続きから数える。位置ごとに木を根からたどると、置き換える所が多い編集がほとんどその時間になる。
pub(crate) struct Walk<'a> {
    text: &'a Text,
    /// 今いる塊と、その先頭の位置。
    chunk: &'a str,
    start: usize,
    at: usize,
    place: LineCol,
}

impl<'a> Walk<'a> {
    pub(crate) fn new(text: &'a Text) -> Self {
        let (chunk, start) = text.chunk_at(0).unwrap_or_default();
        Self { text, chunk, start, at: 0, place: LineCol::default() }
    }

    /// `at` の行と桁。前へ戻ってもよいが、数え進めるより遅い。
    pub(crate) fn line_col(&mut self, at: usize) -> LineCol {
        if (self.at..=self.start + self.chunk.len()).contains(&at) {
            let at = self.chunk.floor_char_boundary(at - self.start);
            self.place = self.place.after(&self.chunk[self.at - self.start..at]);
            self.at = self.start + at;
        } else {
            self.at = self.text.floor(at);
            self.place = self.text.line_col(self.at);
            (self.chunk, self.start) = self.text.chunk_at(self.at).unwrap_or_default();
        }
        self.place
    }
}

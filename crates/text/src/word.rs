//! 単語の境界。日本語は ICU の辞書で区切る。

use std::{ops::Range, sync::LazyLock};

use constants::text::WORD_WINDOW_BYTES;
use icu_segmenter::{WordSegmenter, WordSegmenterBorrowed, options::WordBreakInvariantOptions};

use crate::Text;

static SEGMENTER: LazyLock<WordSegmenterBorrowed<'static>> =
    LazyLock::new(|| WordSegmenter::new_auto(WordBreakInvariantOptions::default()));

/// 区切りごとの範囲と、それが単語 (空白や記号でない) か。
fn segments(s: &str) -> impl Iterator<Item = (Range<usize>, bool)> {
    let mut start = 0;
    SEGMENTER.segment_str(s).iter_with_word_type().filter_map(move |(end, kind)| {
        let range = start..end;
        start = end;
        (!range.is_empty()).then(|| (range, kind.is_word_like()))
    })
}

impl Text {
    /// `at` から前方で、最初の単語の終わり。無ければ末尾。
    pub fn next_word_end(&self, at: usize) -> usize {
        let mut at = self.floor(at);
        while at < self.len() {
            let window = self.slice(at..at + WORD_WINDOW_BYTES);
            if let Some((word, _)) = segments(&window).find(|(_, is_word)| *is_word) {
                return at + word.end;
            }
            at += window.len();
        }
        self.len()
    }

    /// `at` から後方で、最初の単語の始まり。無ければ先頭。
    pub fn prev_word_start(&self, at: usize) -> usize {
        let mut at = self.floor(at);
        while at > 0 {
            let start = self.floor(at.saturating_sub(WORD_WINDOW_BYTES));
            let window = self.slice(start..at);
            if let Some((word, _)) = segments(&window).filter(|(_, is_word)| *is_word).last() {
                return start + word.start;
            }
            at = start;
        }
        0
    }

    /// `at` を含む区切り (単語、または空白や記号の並び) の範囲。
    pub fn word_range_at(&self, at: usize) -> Range<usize> {
        let at = self.floor(at);
        let line = self.line_range(self.line_of(at));
        let start = self.floor(at.saturating_sub(WORD_WINDOW_BYTES / 2)).max(line.start);
        let end = self.floor(at + WORD_WINDOW_BYTES / 2).min(line.end);
        let window = self.slice(start..end);
        segments(&window)
            .map(|(r, _)| start + r.start..start + r.end)
            .find(|r| r.contains(&at))
            .unwrap_or(at..at)
    }
}

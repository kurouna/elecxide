//! 単語の境界。日本語は ICU の辞書で区切る。

use std::{ops::Range, sync::LazyLock};

use constants::text::{WORD_MAX_BYTES, WORD_WINDOW_BYTES};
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

/// 調べた所の端に接する語は、そこで切れているだけかもしれない。
///
/// 調べる長さを倍にしながら、`look` が答えるまで試す。`look` に渡すのは、長さと、もう広げないか。
fn widen<T>(look: impl Fn(usize, bool) -> Option<T>) -> Option<T> {
    let mut size = WORD_WINDOW_BYTES;
    loop {
        let is_widest = size >= WORD_MAX_BYTES;
        let found = look(size, is_widest);
        if found.is_some() || is_widest {
            return found;
        }
        size *= 2;
    }
}

impl Text {
    /// `at` から前方で、最初の単語の終わり。無ければ末尾。
    pub fn next_word_end(&self, at: usize) -> usize {
        let mut at = self.floor(at);
        while at < self.len() {
            let found = widen(|size, is_widest| {
                let window = self.slice(at..at + size);
                let is_whole = is_widest || at + window.len() == self.len();
                let word = segments(&window).find(|(_, is_word)| *is_word);
                match word {
                    Some((word, _)) => (word.end < window.len() || is_whole).then_some(Ok(at + word.end)),
                    None => Some(Err(at + window.len())),
                }
            });
            match found {
                Some(Err(next)) => at = next,
                Some(Ok(end)) => return end,
                None => break,
            }
        }
        self.len()
    }

    /// `at` から後方で、最初の単語の始まり。無ければ先頭。
    pub fn prev_word_start(&self, at: usize) -> usize {
        let mut at = self.floor(at);
        while at > 0 {
            let found = widen(|size, is_widest| {
                let start = self.floor(at.saturating_sub(size));
                let window = self.slice(start..at);
                let word = segments(&window).filter(|(_, is_word)| *is_word).last();
                match word {
                    Some((word, _)) => {
                        (word.start > 0 || start == 0 || is_widest).then_some(Ok(start + word.start))
                    }
                    None => Some(Err(start)),
                }
            });
            match found {
                Some(Err(next)) => at = next,
                Some(Ok(start)) => return start,
                None => break,
            }
        }
        0
    }

    /// `at` を含む区切り (単語、または空白や記号の並び) の範囲。
    pub fn word_range_at(&self, at: usize) -> Range<usize> {
        let at = self.floor(at);
        let line = self.line_range(self.line_of(at));
        let found = widen(|size, is_widest| {
            let start = self.floor(at.saturating_sub(size / 2)).max(line.start);
            let end = self.floor(at + size / 2).min(line.end);
            let window = self.slice(start..end);
            let mut all = segments(&window).map(|(r, _)| start + r.start..start + r.end);
            let word = all.find(|r| r.contains(&at)).unwrap_or(at..at);
            let is_cut = word.start == start && start > line.start || word.end == end && end < line.end;
            (!is_cut || is_widest).then_some(word)
        });
        found.unwrap_or(at..at)
    }
}

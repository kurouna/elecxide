//! 単語の境界。日本語は ICU の辞書で区切る。

use std::{ops::Range, sync::LazyLock};

use constants::text::{WORD_MAX_BYTES, WORD_WINDOW_BYTES};
use icu_segmenter::{WordSegmenter, WordSegmenterBorrowed, options::WordBreakInvariantOptions};

use crate::Text;

static SEGMENTER: LazyLock<WordSegmenterBorrowed<'static>> =
    LazyLock::new(|| WordSegmenter::new_auto(WordBreakInvariantOptions::default()));

struct Segment {
    range: Range<usize>,
    /// 単語か。空白や記号なら `false`。
    is_word: bool,
    /// 調べた所の外に何があっても、この区切りは変わらないか。
    is_sure: bool,
}

/// 区切りごとの範囲。`ends` は、`s` の始まりと終わりが、その先を調べなくてよい端か。
///
/// 語がそこで切れるかは、隣の区切りの先の文字で決まる (`can'` は `t` が続けば 1 つの語)。だから、隣の区切りも
/// 端に接していないときだけ、確かとする。
fn segments(s: &str, ends: [bool; 2]) -> impl Iterator<Item = Segment> {
    let mut start = 0;
    let all = SEGMENTER.segment_str(s).iter_with_word_type().filter_map(move |(end, kind)| {
        let range = start..end;
        start = end;
        (!range.is_empty()).then(|| (range, kind.is_word_like()))
    });
    let (mut all, mut before) = (all.peekable(), None);
    std::iter::from_fn(move || {
        let (range, is_word) = all.next()?;
        let before = before.replace(range.start);
        let is_sure =
            [before.is_some_and(|start| start > 0), all.peek().is_some_and(|(after, _)| after.end < s.len())];
        Some(Segment { range, is_word, is_sure: (0..2).all(|side| ends[side] || is_sure[side]) })
    })
}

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
                let word = segments(&window, [true, at + window.len() == self.len()]).find(|s| s.is_word);
                match word {
                    Some(word) => (word.is_sure || is_widest).then_some(Ok(at + word.range.end)),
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
                let word = segments(&window, [start == 0, true]).filter(|s| s.is_word).last();
                match word {
                    Some(word) => (word.is_sure || is_widest).then_some(Ok(start + word.range.start)),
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
            let mut all = segments(&window, [start == line.start, end == line.end]);
            match all.find(|s| s.range.contains(&(at - start))) {
                Some(Segment { range, is_sure, .. }) => {
                    (is_sure || is_widest).then_some(start + range.start..start + range.end)
                }
                None => Some(at..at),
            }
        });
        found.unwrap_or(at..at)
    }
}

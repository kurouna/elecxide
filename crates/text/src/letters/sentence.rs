//! 文の境界。英文は終止符と閉じ括弧・引用符の後 (空白か行末が続くとき)、和文は句点と閉じ括弧の後、または改行。

use std::{ops::Range, sync::LazyLock};

use constants::text::SCAN_WINDOW_BYTES;
use regex::Regex;

use crate::Text;

static SENTENCE_END: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(clippy::unwrap_used, reason = "固定の式で、テストが通ることを確かめている")]
    Regex::new(r#"(?<en>[.?!]+[\])"']*)(?:[ \t\n]+|$)|(?<ja>[。？！]+[』」）】\])]*)[ \t\n]*|(?<nl>\n)"#)
        .unwrap()
});

/// 文の終わりと、その後ろの空白を飛ばした次の文の始まり。
fn ends(s: &str) -> impl Iterator<Item = Range<usize>> {
    SENTENCE_END.captures_iter(s).filter_map(|c| {
        let whole = c.get(0)?;
        let end = c.name("en").or_else(|| c.name("ja")).map_or(whole.start(), |m| m.end());
        Some(end..whole.end())
    })
}

/// 空白を除いた文の範囲。
pub fn sentence_ranges(s: &str) -> Vec<Range<usize>> {
    let mut start = 0;
    let mut out = Vec::new();
    let mut push = |range: Range<usize>| {
        let part = &s[range.clone()];
        let trimmed = part.trim_start();
        let from = range.end - trimmed.len();
        let to = from + trimmed.trim_end().len();
        if from < to {
            out.push(from..to);
        }
    };
    for end in ends(s) {
        push(start..end.start);
        start = end.end;
    }
    push(start..s.len());
    out
}

impl Text {
    /// `at` より後ろの最初の文末。無ければ末尾。
    pub fn next_sentence_end(&self, at: usize) -> usize {
        let at = self.floor(at);
        let mut size = SCAN_WINDOW_BYTES;
        loop {
            let window = self.slice(at..at + size);
            let last = at + window.len() == self.len();
            // 窓の端で切れた文末は、広げて見直す
            match ends(&window).find(|e| e.start > 0) {
                Some(e) if last || e.end < window.len() => return at + e.start,
                _ if last => return self.len(),
                _ => size *= 2,
            }
        }
    }

    /// `at` より前の、いちばん近い文の始まり。無ければ先頭。
    pub fn prev_sentence_start(&self, at: usize) -> usize {
        let at = self.floor(at);
        let mut size = SCAN_WINDOW_BYTES;
        loop {
            let start = self.line_start(self.line_of(at.saturating_sub(size)));
            let window = self.slice(start..at);
            let is_space = |c: char| c.is_whitespace() && c != '\n';
            let found = ends(&window)
                .map(|e| e.end + window[e.end..].len() - window[e.end..].trim_start_matches(is_space).len())
                .take_while(|&s| start + s < at)
                .last();
            match found {
                Some(s) => return start + s,
                None if start == 0 => return 0,
                None => size *= 2,
            }
        }
    }
}

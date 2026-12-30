//! 検索。文字列は本文を流し読みし、正規表現は、前向きなら残りの本文を 1 つにつないで、後ろ向きなら後ろから少しずつ広げて探す。

use std::ops::Range;

use constants::text::SCAN_WINDOW_BYTES;
use regex::{Captures, Regex, RegexBuilder};

use crate::Text;

/// 後ろ向きの検索で、届かない一致の中を調べ直す量。渡した文字の長さの倍数。
const RETRIES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
}

pub type Match = Range<usize>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternError(pub String);

impl std::fmt::Display for PatternError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PatternError {}

/// 大文字と小文字を区別するか。設定で区別するか、検索する文字に大文字があれば区別する。
pub fn is_case_sensitive(query: &str, always: bool) -> bool {
    always || query.contains(|c: char| c.is_ascii_uppercase())
}

/// 組み立て済みの検索語。
#[derive(Clone, Debug)]
pub struct Pattern {
    regex: Regex,
    /// 一致の長さの上限 (バイト)。文字列の検索だけが持ち、これがあれば流し読みできる。
    max_len: Option<usize>,
}

impl Pattern {
    pub fn literal(query: &str, always_case_sensitive: bool) -> Self {
        let regex = RegexBuilder::new(&regex::escape(query))
            .case_insensitive(!is_case_sensitive(query, always_case_sensitive))
            .size_limit(usize::MAX)
            .build();
        #[expect(clippy::expect_used, reason = "エスケープした文字列は必ず正しい式になる")]
        let regex = regex.expect("escaped literal");
        // 大文字と小文字で長さの違う文字 (İ など) があるので、1 文字の最大の長さで見積もる
        Self { regex, max_len: Some(query.chars().count() * char::MAX_LEN_UTF8) }
    }

    pub fn regexp(pattern: &str, always_case_sensitive: bool) -> Result<Self, PatternError> {
        RegexBuilder::new(pattern)
            .case_insensitive(!is_case_sensitive(pattern, always_case_sensitive))
            .multi_line(true)
            .build()
            .map(|regex| Self { regex, max_len: None })
            .map_err(|e| PatternError(first_reason(&e)))
    }

    pub fn is_regexp(&self) -> bool {
        self.max_len.is_none()
    }

    /// 正規表現のグループの数 (全体を除く)。
    pub fn groups(&self) -> usize {
        self.regex.captures_len() - 1
    }

    /// 1 つの文字列の中の一致。
    pub fn matches_in<'a>(&'a self, s: &'a str) -> impl Iterator<Item = Match> + 'a {
        self.regex.find_iter(s).map(|m| m.range())
    }

    /// `s` の `from` 以後の一致。その前の文字も、式の条件に使う。
    pub fn matches_from<'a>(&'a self, s: &'a str, from: usize) -> impl Iterator<Item = Match> + 'a {
        let (mut at, mut last) = (Some(from), None);
        std::iter::from_fn(move || {
            loop {
                let m = self.regex.find_at(s, at?)?;
                // 一致のすぐ後ろの空の一致は数えない
                if m.is_empty() && last == Some(m.end()) {
                    at = s[m.end()..].chars().next().map(|c| m.end() + c.len_utf8());
                    continue;
                }
                (at, last) = (Some(m.end()), Some(m.end()));
                return Some(m.range());
            }
        })
    }

    pub fn captures_at<'h>(&self, s: &'h str, at: usize) -> Option<Captures<'h>> {
        self.regex.captures_at(s, at)
    }

    /// `from` 以後に始まる最初の一致。
    pub fn find_forward(&self, text: &Text, from: usize) -> Option<Match> {
        let from = text.floor(from);
        let Some(max_len) = self.max_len else {
            let start = with_context(text, from);
            let rest = text.slice(start..text.len());
            return self.regex.find_at(&rest, from - start).map(|m| start + m.start()..start + m.end());
        };
        let mut start = from;
        loop {
            let end = text.floor(start + SCAN_WINDOW_BYTES.max(max_len * 2));
            let window = text.slice(start..end);
            if let Some(m) = self.regex.find(&window) {
                return Some(start + m.start()..start + m.end());
            }
            if end == text.len() {
                return None;
            }
            start = text.floor(end - max_len);
        }
    }

    /// `before` 以前に終わる最後の一致。
    pub fn find_backward(&self, text: &Text, before: usize) -> Option<Match> {
        let before = text.floor(before);
        let Some(max_len) = self.max_len else {
            return self.find_backward_regexp(text, before);
        };
        let mut end = before;
        loop {
            let start = text.floor(end.saturating_sub(SCAN_WINDOW_BYTES.max(max_len * 2)));
            let window = text.slice(start..end);
            if let Some(m) = self.last_in(&window, 0, end - start) {
                return Some(start + m.start..start + m.end);
            }
            if start == 0 {
                return None;
            }
            end = text.ceil(start + max_len);
        }
    }

    /// 後ろから、読む所を倍にしながら探す。`$` のように後ろの文字を見る式のために、`before` のある行の終わりまで渡す。
    /// その先の行は無いものとする。
    fn find_backward_regexp(&self, text: &Text, before: usize) -> Option<Match> {
        let end = text.ceil(text.line_range(text.line_of(before)).end + 1);
        let mut size = SCAN_WINDOW_BYTES;
        loop {
            let from = text.floor(before.saturating_sub(size));
            let start = with_context(text, from);
            let window = text.slice(start..end);
            if let Some(m) = self.last_in(&window, from - start, before - start) {
                return Some(start + m.start..start + m.end);
            }
            if from == 0 {
                return None;
            }
            size *= 2;
        }
    }

    /// `from` 以後に始まり `limit` 以前に終わる一致のうち、いちばん後ろで始まるもの。重なる一致も見る。
    ///
    /// 始まりを 1 文字ずつずらして探し直すと、行末まで伸びる式で長さの 2 乗の時間が掛かる。重ならない一致をたどってから、
    /// 最後の一致の中だけを二分して探す。
    fn last_in(&self, s: &str, from: usize, limit: usize) -> Option<Match> {
        let next = |at: usize| s[at..].chars().next().map(|c| at + c.len_utf8());
        // `limit` をまたぐ一致の中に、短い一致があることもある。調べ直すのは、読んだ量の数倍まで
        let mut budget = s.len() * RETRIES;
        let (mut last, mut at) = (None, Some(from));
        while let Some(m) = at.and_then(|at| self.regex.find_at(s, at)).filter(|m| m.start() <= limit) {
            if m.end() <= limit {
                last = Some(m.range());
                at = if m.is_empty() { next(m.end()) } else { Some(m.end()) };
                continue;
            }
            let Some(left) = budget.checked_sub(m.len()) else { break };
            (budget, at) = (left, next(m.start()));
        }
        let mut last = last?;
        let mut end = last.end;
        let mut start = next(last.start).unwrap_or(end);
        let mut middle = start;
        while start < end {
            let found = self.regex.find_at(s, middle).filter(|m| m.start() < end && m.end() <= limit);
            if let Some(m) = found {
                last = m.range();
                start = next(m.start()).unwrap_or(end);
            } else {
                end = middle;
            }
            middle = s.floor_char_boundary(start.midpoint(end.max(start)));
        }
        Some(last)
    }
}

/// `at` の 1 文字前。`^` や `\b` のように前の文字を見る式のために、そこから渡す。
fn with_context(text: &Text, at: usize) -> usize {
    text.floor(at.saturating_sub(1))
}

/// `regex` の誤りの説明は複数行で式の図を含む。エコー行に出せる理由だけを取り出す。
fn first_reason(e: &regex::Error) -> String {
    let all = e.to_string();
    all.lines().rev().find_map(|l| l.strip_prefix("error: ")).unwrap_or(all.trim()).to_owned()
}

//! 検索。文字列は本文を流し読みし、正規表現は本文を 1 つにつないで探す。

use std::ops::Range;

use constants::text::SCAN_WINDOW_BYTES;
use regex::{Captures, Regex, RegexBuilder};

use crate::Text;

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

    pub fn captures_at<'h>(&self, s: &'h str, at: usize) -> Option<Captures<'h>> {
        self.regex.captures_at(s, at)
    }

    /// `from` 以後に始まる最初の一致。
    pub fn find_forward(&self, text: &Text, from: usize) -> Option<Match> {
        let from = text.floor(from);
        let Some(max_len) = self.max_len else {
            let all = text.slice(0..text.len());
            return self.regex.find_at(&all, from).map(|m| m.range());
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
            let all = text.slice(0..text.len());
            return self.last_in(&all, before);
        };
        let mut end = before;
        loop {
            let start = text.floor(end.saturating_sub(SCAN_WINDOW_BYTES.max(max_len * 2)));
            let window = text.slice(start..end);
            if let Some(m) = self.last_in(&window, end - start) {
                return Some(start + m.start..start + m.end);
            }
            if start == 0 {
                return None;
            }
            end = text.ceil(start + max_len);
        }
    }

    /// `s` の中で `limit` 以前に終わる最後の一致。重なる一致も見る。
    fn last_in(&self, s: &str, limit: usize) -> Option<Match> {
        let mut last = None;
        let mut at = 0;
        while let Some(m) = self.regex.find_at(s, at) {
            if m.start() > limit {
                break;
            }
            if m.end() <= limit {
                last = Some(m.range());
            }
            match s[m.start()..].chars().next() {
                Some(c) => at = m.start() + c.len_utf8(),
                None => break,
            }
        }
        last
    }
}

/// `regex` の誤りの説明は複数行で式の図を含む。エコー行に出せる理由だけを取り出す。
fn first_reason(e: &regex::Error) -> String {
    let all = e.to_string();
    all.lines().rev().find_map(|l| l.strip_prefix("error: ")).unwrap_or(all.trim()).to_owned()
}

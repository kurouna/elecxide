//! 検索。文字列は本文を流し読みし、正規表現は、前向きなら残りの本文を 1 つにつないで、後ろ向きなら後ろから少しずつ広げて探す。
//!
//! 後ろ向きの検索では、探す所をまたぐ一致が、中で終わる一致を隠さないようにする ([`Pattern::inside`])。

use std::ops::Range;
use std::sync::OnceLock;

use constants::text::{MATCH_CONTEXT_BYTES, SCAN_WINDOW_BYTES};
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

/// 大文字があるか。あれば、大文字と小文字を区別して探す。
fn has_capital(query: &str) -> bool {
    query.contains(|c: char| c.is_ascii_uppercase())
}

/// 正規表現が探す文字に、大文字があるか。`\W` のような記号や、グループの名前は数えない。
fn has_capital_to_match(pattern: &str) -> bool {
    let mut rest = pattern;
    // `[…]` の中では、`(?` もただの文字
    let mut depth = 0usize;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        rest = match c {
            '\\' => after_escape(after),
            '(' if depth == 0 => after_group(after),
            _ => after,
        };
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            'A'..='Z' => return true,
            _ => {}
        }
    }
    false
}

/// `\` の後ろの、1 つの記号の終わりから後。
fn after_escape(rest: &str) -> &str {
    let mut chars = rest.chars();
    let digits = match chars.next() {
        Some('x') => 2,
        Some('u') => 4,
        Some('U') => 8,
        Some('p' | 'P') => 1,
        _ => return chars.as_str(),
    };
    let body = chars.as_str();
    if let Some(named) = body.strip_prefix('{') {
        return named.split_once('}').map_or("", |(_, rest)| rest);
    }
    body.char_indices().nth(digits).map_or("", |(end, _)| &body[end..])
}

/// `(` の後ろの、グループの名前や指定の後。
fn after_group(rest: &str) -> &str {
    let Some(special) = rest.strip_prefix('?') else { return rest };
    if special.starts_with(['<', 'P']) {
        return special.split_once('>').map_or("", |(_, rest)| rest);
    }
    special.trim_start_matches(|c: char| c.is_ascii_alphabetic() || c == '-')
}

/// 正規表現の中で、その文字のまま探すもの。
pub fn literally(text: &str) -> String {
    regex::escape(text)
}

/// 組み立て済みの検索語。
#[derive(Clone, Debug)]
pub struct Pattern {
    regex: Regex,
    /// 式の後ろに「何か 1 文字」を足したもの。探す所の次の 1 文字まで渡せば、探す所の中で終わる一致だけが見つかり、しかも
    /// `$` や `\b` は次の文字を見て決まる。使うのは後ろ向きの検索だけなので、文字列の検索では、使うときに組み立てる。
    inside: OnceLock<Regex>,
    ignores_case: bool,
    /// 一致の長さの上限 (バイト)。文字列の検索だけが持ち、これがあれば流し読みできる。
    max_len: Option<usize>,
}

impl Pattern {
    /// 大文字があるか、`always_case_sensitive` なら、大文字と小文字を区別する。
    pub fn literal(query: &str, always_case_sensitive: bool) -> Self {
        Self::words(&[query], !(always_case_sensitive || has_capital(query)))
    }

    /// どれか 1 つの文字列。同じ所から始まるなら、`words` の先のものにする。
    pub fn any_of<S: AsRef<str>>(words: &[S], is_case_sensitive: bool) -> Self {
        Self::words(words, !is_case_sensitive)
    }

    fn words<S: AsRef<str>>(words: &[S], ignores_case: bool) -> Self {
        let words = || words.iter().map(AsRef::as_ref);
        // 大文字と小文字で長さの違う文字 (İ など) があるので、1 文字の最大の長さで見積もる
        let longest = words().map(|word: &str| word.chars().count()).max().unwrap_or(0);
        let max_len = Some(longest * char::MAX_LEN_UTF8);
        let query = words().map(regex::escape).collect::<Vec<_>>().join("|");
        // 探すものが無ければ、どこにも一致しない。空の式だと、どこにでも一致する
        let query = if words().len() == 0 { NOTHING.to_owned() } else { query };
        Self { regex: escaped(&query, ignores_case), inside: OnceLock::new(), ignores_case, max_len }
    }

    fn inside(&self) -> &Regex {
        self.inside.get_or_init(|| escaped(&followed(self.regex.as_str()), self.ignores_case))
    }

    pub fn regexp(pattern: &str, always_case_sensitive: bool) -> Result<Self, PatternError> {
        let ignores_case = !(always_case_sensitive || has_capital_to_match(pattern));
        let build = |pattern: &str| {
            RegexBuilder::new(pattern).case_insensitive(ignores_case).multi_line(true).build()
        };
        let make = || {
            let regex = build(pattern)?;
            // `(?x)` の注釈で終わる式は、改行しないと、後ろに足したものまで注釈になる
            let inside = build(&followed(pattern)).or_else(|_| build(&followed(&format!("{pattern}\n"))))?;
            Ok(Self { regex, inside: inside.into(), ignores_case, max_len: None })
        };
        make().map_err(|e| PatternError(first_reason(&e)))
    }

    pub fn is_case_sensitive(&self) -> bool {
        !self.ignores_case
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

    /// `range` にかかる一致。`range` が行の一部でも、行の端と取り違えず、外へはみ出す一致も見つける。
    ///
    /// 読むのは前後 `MATCH_CONTEXT_BYTES` までなので、それより長い一致や、長い行の中での区切り方は、全体とは違いうる。
    pub fn matches_across(&self, text: &Text, range: Range<usize>) -> Vec<Match> {
        let from = text.floor(range.start.saturating_sub(MATCH_CONTEXT_BYTES));
        let start = with_context(text, from);
        let part = text.slice(start..text.ceil(range.end + MATCH_CONTEXT_BYTES));
        self.matches_from(&part, from - start)
            .map(|m| start + m.start..start + m.end)
            .skip_while(|m| m.end <= range.start)
            .take_while(|m| m.start < range.end)
            .filter(|m| !m.is_empty())
            .collect()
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

    /// `before` 以前に終わる一致のうち、いちばん後ろで始まるもの。後ろから、読む所を倍にしながら探す。
    pub fn find_backward(&self, text: &Text, before: usize) -> Option<Match> {
        let before = text.floor(before);
        let end = text.ceil(before + 1);
        let mut size = SCAN_WINDOW_BYTES.max(self.max_len.unwrap_or(0) * 2);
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
    /// `s` は、`limit` の次の 1 文字までの本文。
    ///
    /// 始まりを 1 文字ずつずらして探し直すと、行末まで伸びる式で長さの 2 乗の時間が掛かる。「ここから後ろに一致があるか」は、
    /// 後ろへ行くほど無くなる一方なので、二分して探せる。
    fn last_in(&self, s: &str, from: usize, limit: usize) -> Option<Match> {
        let (regex, extra) =
            if s.len() > limit { (self.inside(), s.len() - limit) } else { (&self.regex, 0) };
        let find = |at: usize| {
            let m = regex.find_at(s, at)?;
            let end = if extra == 0 { m.end() } else { s.floor_char_boundary(m.end() - 1) };
            Some(m.start()..end)
        };
        // 終わりの次は、終わりより後ろの番号にして、二分を終わらせる
        let next = |at: usize| s.ceil_char_boundary(at + 1).max(at + 1);
        let mut last = find(from)?;
        let (mut start, mut end) = (next(last.start), next(limit));
        while start < end {
            let middle = s.floor_char_boundary(start.midpoint(end)).max(start);
            match find(middle).filter(|m| m.start <= limit) {
                Some(m) => (start, last) = (next(m.start), m),
                None => end = middle,
            }
        }
        Some(last)
    }
}

/// どこにも一致しない式。
const NOTHING: &str = r"[^\s\S]";

/// エスケープした文字列から組み立てる。
fn escaped(pattern: &str, ignores_case: bool) -> Regex {
    let mut builder = RegexBuilder::new(pattern);
    let regex = builder.case_insensitive(ignores_case).size_limit(usize::MAX).build();
    #[expect(clippy::expect_used, reason = "エスケープした文字列は必ず正しい式になる")]
    regex.expect("escaped literal")
}

/// 後ろに、何か 1 文字が続く所。
fn followed(pattern: &str) -> String {
    format!("(?:{pattern})(?s:.)")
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

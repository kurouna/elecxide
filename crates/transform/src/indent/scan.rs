//! 括弧を数える走査。文字列とコメントの中は飛ばす。

use text::SPACES;

use super::dialect::{Backticks, Dialect, HashComments, RawStrings};

/// 行の始めにいる所。文字列とコメントは行をまたぐことがある。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Place {
    Code,
    /// ブロックコメント。入れ子の深さ。
    Comment(usize),
    Quoted(u8),
    Raw(RawEnd),
}

/// エスケープの効かない文字列の終わり方。
#[derive(Clone, Debug, PartialEq, Eq)]
struct RawEnd {
    terminator: String,
    /// 2 つ続いたら閉じない (C# の `""`)。
    doubling: bool,
    /// `\` でエスケープする。
    escapes: bool,
    /// 並んだ引用符の、終わりの分で閉じる (`"""say "hi""""`)。
    takes_run: bool,
}

/// 開いたままの括弧。閉じるときは、開いたときに深くした分だけ戻す。
#[derive(Debug)]
struct Open {
    bracket: u8,
    levels: i64,
    line: usize,
}

/// 1 行での段の増減。括弧の数ではない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Levels {
    /// 途中で最も浅くなった所 (0 以下)。行頭に並ぶ閉じ括弧の分で、この行自身の字下げになる。
    pub lowest: i64,
    /// 行全体の増減。
    pub net: i64,
}

#[derive(Debug)]
pub(super) struct Scanner {
    dialect: &'static Dialect,
    place: Place,
    open: Vec<Open>,
    line: usize,
    last: Option<u8>,
}

impl Scanner {
    pub fn new(dialect: &'static Dialect) -> Self {
        Self { dialect, place: Place::Code, open: Vec::new(), line: 0, last: None }
    }

    /// 前の行から続く文字列かコメントの中にいる。行頭の空白も中身なので、変えてはいけない。
    pub fn continues(&self) -> bool {
        self.place != Place::Code
    }

    /// 開いたままの括弧を忘れる。続いている文字列とコメントは残す。
    pub fn forget_brackets(&mut self) {
        self.open.clear();
    }

    /// 括弧の外で、本文が `c` で終わっている。
    pub fn ends_with(&self, c: u8) -> bool {
        self.open.is_empty() && self.last == Some(c)
    }

    pub fn line(&mut self, line: &str) -> Levels {
        self.line += 1;
        self.rest(line)
    }

    /// 同じ行の続き。
    ///
    /// 同じ行で開いたままの `(` `[` は、後から開いた `{` に段を譲る。`xs.forEach((x) => {` は
    /// 括弧が 2 つでも 1 段で、`});` で 1 段戻る。`{` どうしは譲らない。
    pub fn rest(&mut self, line: &str) -> Levels {
        let bytes = line.as_bytes();
        let mut levels = Levels::default();
        let mut closed_brace = false;
        let mut i = 0;
        self.last = None;
        let mut ahead = Ahead::default();
        while let Some(&c) = bytes.get(i) {
            if self.continues() {
                i = self.skip(line, i);
                continue;
            }
            if self.dialect.bare_urls
                && let Some(end) = ahead.bare_url(line, i)
            {
                i = end;
                continue;
            }
            if let Some((end, len)) = raw_string(self.dialect.raw_strings, line, i) {
                self.place = Place::Raw(end);
                i += len;
                continue;
            }
            let next = bytes.get(i + 1).copied();
            if self.dialect.slash_comments && c == b'/' {
                match next {
                    Some(b'/') => break,
                    Some(b'*') => {
                        self.place = Place::Comment(1);
                        i += 2;
                        continue;
                    }
                    _ => {}
                }
            }
            if c == b'#' {
                match self.dialect.hash_comments {
                    HashComments::All => break,
                    HashComments::AtWords if starts_word(&bytes[..i]) => break,
                    HashComments::ExceptVariables
                        if !bytes[..i].ends_with(b"$") && !bytes[..i].ends_with(b"${") =>
                    {
                        break;
                    }
                    HashComments::ExceptAttributes if next != Some(b'[') => break,
                    _ => {}
                }
            }
            if !matches!(c, b' ' | b'\t') {
                self.last = Some(c);
            }
            i += match c {
                b'/' if self.dialect.regex => ahead.regex_len(line, i).unwrap_or(1),
                // 生の文字列の始まりでなければ、並びのどこから見ても同じ
                b'#' => run_len(&line[i..], '#'),
                b'\'' if self.dialect.lifetimes => char_literal_len(&line[i..]).unwrap_or(1),
                b'\'' if self.dialect.digit_separators && separates_digits(bytes, i) => 1,
                b'"' | b'\'' => {
                    self.place = Place::Quoted(c);
                    1
                }
                b'`' if self.dialect.backticks != Backticks::None => {
                    self.place = Place::Quoted(c);
                    1
                }
                b'{' | b'[' | b'(' => {
                    if c == b'{' {
                        // 同じ行の `{` より前のものは、もう譲っている。毎回たどると、括弧ばかりの長い行で固まる
                        let is_first =
                            |o: &&mut Open| o.line == self.line && o.bracket != b'{' && o.levels != 0;
                        for open in self.open.iter_mut().rev().take_while(is_first) {
                            levels.net -= std::mem::take(&mut open.levels);
                        }
                    }
                    self.open.push(Open { bracket: c, levels: 1, line: self.line });
                    levels.net += 1;
                    1
                }
                b'}' | b']' | b')' => {
                    // 数え始める前に開いた括弧は、`{` に段を譲っていたかを閉じ方から推し量る
                    let guess = i64::from(c == b'}' || !closed_brace);
                    levels.net -= self.open.pop().map_or(guess, |open| open.levels);
                    levels.lowest = levels.lowest.min(levels.net);
                    closed_brace |= c == b'}';
                    1
                }
                _ => 1,
            };
        }
        // 引用符の文字列は行をまたげない。閉じ忘れで後ろの行を飲み込まない
        if matches!(self.place, Place::Quoted(b'"' | b'\'')) {
            self.place = Place::Code;
        }
        levels
    }

    /// 文字列かコメントの中を進む。
    fn skip(&mut self, line: &str, i: usize) -> usize {
        let bytes = line.as_bytes();
        let c = bytes[i];
        let next = bytes.get(i + 1).copied();
        match &mut self.place {
            Place::Code => i + 1,
            Place::Comment(depth) => match (c, next) {
                (b'*', Some(b'/')) => {
                    *depth -= 1;
                    if *depth == 0 {
                        self.place = Place::Code;
                    }
                    i + 2
                }
                (b'/', Some(b'*')) if self.dialect.nested_comments => {
                    *depth += 1;
                    i + 2
                }
                _ => i + 1,
            },
            Place::Quoted(quote) => {
                let is_raw = *quote == b'`' && self.dialect.backticks == Backticks::Raw;
                if c == b'\\' && !is_raw {
                    return i + 2;
                }
                if c == *quote {
                    self.place = Place::Code;
                }
                i + 1
            }
            Place::Raw(end) => match end.find(line, i) {
                Some(at) => {
                    self.place = Place::Code;
                    at
                }
                None => line.len(),
            },
        }
    }
}

impl RawEnd {
    /// 終わりの次の位置。
    fn find(&self, line: &str, mut from: usize) -> Option<usize> {
        loop {
            let found = from + line[from..].find(&self.terminator)?;
            if self.escapes {
                let slashes = line[from..found].bytes().rev().take_while(|c| *c == b'\\').count();
                if slashes % 2 == 1 {
                    from = found + 1;
                    continue;
                }
            }
            let mut end = found + self.terminator.len();
            if self.takes_run {
                end += line.as_bytes()[end..].iter().take_while(|c| **c == line.as_bytes()[found]).count();
            }
            if !(self.doubling && line[end..].starts_with(&self.terminator)) {
                return Some(end);
            }
            from = end + self.terminator.len();
        }
    }
}

/// シェルで、次の文字から語が始まるか。`${line%% #*}` の中では、空白の後でも始まらない。
fn starts_word(before: &[u8]) -> bool {
    /// `${` を探して遡る長さ。
    const NEAR: usize = 128;
    let is_open = || {
        let near = &before[before.len().saturating_sub(NEAR)..];
        let open = near.windows(2).rposition(|pair| pair == b"${");
        open.is_some_and(|at| !near[at..].contains(&b'}'))
    };
    before.last().is_none_or(|c| b" \t;&|()<>".contains(c)) && !is_open()
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// `i` の `'` が、`1'000` や `0xFF'FF` の桁区切りか。`u8'a'` は、数字の後でも文字の始まり。
fn separates_digits(bytes: &[u8], i: usize) -> bool {
    /// 数を遡る長さ。どんな数でも、これより短い。
    const NUMBER_MAX: usize = 128;
    let is_part = |c: &&u8| is_word(**c) || matches!(c, b'\'' | b'.');
    let len = bytes[..i].iter().rev().take(NUMBER_MAX).take_while(is_part).count();
    // `.5` のように、点から始まる数もある
    let number = &bytes[i - len..i];
    let first = number.strip_prefix(b".").unwrap_or(number).first();
    first.is_some_and(u8::is_ascii_digit) && bytes.get(i + 1).is_some_and(u8::is_ascii_alphanumeric)
}

fn run_len(s: &str, c: char) -> usize {
    s.len() - s.trim_start_matches(c).len()
}

/// `i` から始まる raw string の終わり方と、始まりの記号の長さ。
fn raw_string(kind: RawStrings, line: &str, i: usize) -> Option<(RawEnd, usize)> {
    let c = line.as_bytes()[i];
    let starts = match kind {
        RawStrings::None => false,
        RawStrings::Rust => matches!(c, b'r' | b'b' | b'c'),
        RawStrings::CSharp => matches!(c, b'"' | b'@'),
        RawStrings::Swift => matches!(c, b'"' | b'#'),
        RawStrings::Cpp => c == b'R',
        RawStrings::Tripled { both, .. } => c == b'"' || (both && c == b'\''),
    };
    if !starts {
        return None;
    }
    let (before, rest) = line.split_at(i);
    let ends_word = |s: &str| s.bytes().next_back().is_some_and(is_word);
    let end = |terminator: String| RawEnd { terminator, doubling: false, escapes: false, takes_run: false };
    match kind {
        RawStrings::None => None,
        RawStrings::Tripled { escapes, .. } => {
            let terminator = rest[..1].repeat(3);
            let is_open = rest.starts_with(&terminator);
            is_open.then_some((RawEnd { terminator, doubling: false, escapes, takes_run: true }, 3))
        }
        RawStrings::Rust => {
            let body = rest.strip_prefix(['b', 'c']).unwrap_or(rest).strip_prefix('r')?;
            let hashes = run_len(body, '#');
            let opens = !ends_word(before) && body[hashes..].starts_with('"');
            opens.then(|| (end(format!("\"{}", "#".repeat(hashes))), rest.len() - body.len() + hashes + 1))
        }
        RawStrings::CSharp => {
            if let Some(body) = rest.strip_prefix('@') {
                let body = body.strip_prefix('$').unwrap_or(body).strip_prefix('"')?;
                return Some((RawEnd { doubling: true, ..end("\"".into()) }, rest.len() - body.len()));
            }
            let quotes = run_len(rest, '"');
            (quotes >= 3).then(|| (end("\"".repeat(quotes)), quotes))
        }
        RawStrings::Swift => {
            let hashes = run_len(rest, '#');
            let quotes = match run_len(&rest[hashes..], '"') {
                0 => return None,
                1 | 2 if hashes == 0 => return None,
                1 | 2 => 1,
                _ => 3,
            };
            Some((end("\"".repeat(quotes) + &"#".repeat(hashes)), hashes + quotes))
        }
        RawStrings::Cpp => {
            let body = rest.strip_prefix("R\"")?;
            // 区切りは 16 文字まで。行末までは探さない
            let delimiter = &body[..body.bytes().take(16 + 1).position(|c| c == b'(')?];
            let is_delimiter = !delimiter.contains([' ', '\t', ')', '\\', '"']);
            let opens = is_delimiter && !ends_word(before.trim_end_matches(['L', 'u', 'U', '8']));
            opens.then(|| (end(format!("){delimiter}\"")), 3 + delimiter.len()))
        }
    }
}

/// `'x'` `'\n'` `'\u{1F600}'`。ライフタイムなら `None`。
fn char_literal_len(s: &str) -> Option<usize> {
    let body = &s[1..];
    let inner = if let Some(code) = body.strip_prefix("\\u{") {
        let digits = code.bytes().take_while(|c| c.is_ascii_hexdigit() || *c == b'_').count();
        code[digits..].starts_with('}').then_some(3 + digits + 1)?
    } else if let Some(escaped) = body.strip_prefix('\\') {
        1 + escaped.chars().next()?.len_utf8()
    } else {
        body.chars().next().filter(|c| *c != '\'')?.len_utf8()
    };
    body[inner..].starts_with('\'').then_some(inner + 2)
}

/// 直前にあれば、`/` は割り算ではなく正規表現の始まり。
///
/// `<` を入れると JSX の `</div>` を、`)` `]` を入れると割り算を、正規表現と読んでしまう。
const BEFORE_REGEX: &str = "(,=:[!&|?;+-*%^~";
const WORDS_BEFORE_REGEX: &[&str] = &[
    "return",
    "typeof",
    "case",
    "in",
    "of",
    "instanceof",
    "new",
    "delete",
    "void",
    "throw",
    "yield",
    "await",
    "do",
    "else",
];

/// `i` の `/` が、割り算ではなく正規表現の始まりになる所にあるか。
fn expects_regex(line: &str, i: usize) -> bool {
    let before = line[..i].trim_end_matches(SPACES);
    let head = before.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
    let word = &before[head.len()..];
    if word.is_empty() {
        before.is_empty() || before.ends_with(|c| BEFORE_REGEX.contains(c)) || before.ends_with("=>")
    } else {
        WORDS_BEFORE_REGEX.contains(&word) && !head.ends_with('.')
    }
}

/// 1 行の中で、先に見て分かったこと。閉じないものの始まりが並ぶ長い行で、始まりごとに行末まで読むと固まる。
#[derive(Default)]
struct Ahead {
    /// 正規表現として読んだ所。角括弧の外と中。閉じないと分かった読み方で、また来たら、その先も同じ。
    seen: Vec<[bool; 2]>,
    /// 初めの `url(` から後ろの、飛ばせる `url(…//…)` の始まりと終わり。
    urls: Option<Vec<(usize, usize)>>,
}

impl Ahead {
    /// `i` の `/` から始まり、同じ行で閉じる正規表現の長さ。
    fn regex_len(&mut self, line: &str, i: usize) -> Option<usize> {
        if !expects_regex(line, i) {
            return None;
        }
        self.seen.resize(line.len(), [false; 2]);
        let (mut in_class, mut escaped) = (false, false);
        for (n, c) in line.bytes().enumerate().skip(i + 1) {
            // 逆斜線が効くかは、どこから読み始めても同じなので、覚えなくてよい
            if std::mem::replace(&mut self.seen[n][usize::from(in_class)], true) {
                return None;
            }
            match c {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'[' => in_class = true,
                b']' => in_class = false,
                b'/' if !in_class => return Some(n + 1 - i),
                _ => {}
            }
        }
        None
    }

    /// 引用符の無い `url(…//…)` の次の位置。`//` を行コメントと読まないため。
    fn bare_url(&mut self, line: &str, i: usize) -> Option<usize> {
        if !starts_url(line.as_bytes(), i) {
            return None;
        }
        let urls = self.urls.get_or_insert_with(|| bare_urls(line, i));
        let found = urls.binary_search_by_key(&i, |(start, _)| *start).ok()?;
        Some(urls[found].1)
    }
}

fn starts_url(bytes: &[u8], i: usize) -> bool {
    bytes.get(i..i + 4).is_some_and(|start| start.eq_ignore_ascii_case(b"url("))
}

/// `from` から後ろで、中に `//` があって引用符の無い `url(…)` を、前から順に。
fn bare_urls(line: &str, from: usize) -> Vec<(usize, usize)> {
    let bytes = line.as_bytes();
    let mut found = Vec::new();
    // 開いている `(` の位置と、最後に見た `//` の位置
    let (mut open, mut slashes) = (Vec::new(), None);
    for (n, c) in line.bytes().enumerate().skip(from) {
        match c {
            b'"' | b'\'' | b'`' => open.clear(),
            b'(' => open.push(n),
            b')' => {
                let start = open.pop().and_then(|at: usize| at.checked_sub(3));
                if let Some(start) = start.filter(|at| slashes > Some(*at) && starts_url(bytes, *at)) {
                    found.push((start, n + 1));
                }
            }
            b'/' if bytes.get(n + 1) == Some(&b'/') => slashes = Some(n),
            _ => {}
        }
    }
    found.sort_unstable();
    found
}

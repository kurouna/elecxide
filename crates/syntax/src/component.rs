//! 単一ファイルコンポーネント (Vue、Svelte) を、字句だけで区切る。
//!
//! HTML の文法は `{#if a < b}` や `{() => x}` の `<` と `>` をタグの端と読むので、先に式の所を見つけておく。

use std::ops::Range;

use constants::syntax::{EXPRESSION_BYTES, UNCLOSED_MAX};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Framework {
    /// 本文の `{{ 式 }}` と、`v-if=` `:a=` `@a=` `#a=` の値が式。
    Vue,
    /// どこに書いた `{式}` も式。`{#if 式}` のような命令もある。
    Svelte,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 式を囲むかっこ。
    Brace,
    Keyword,
    /// この言語で読む所。
    Code(&'static str),
}

/// 本文を区切ったもの。どちらも、前から並んで重ならない。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Component {
    pub parts: Vec<(Range<usize>, Kind)>,
    /// HTML として読むと、読み違える所。
    pub hidden: Vec<Range<usize>>,
}

impl Component {
    pub fn of(source: &str, framework: Framework) -> Self {
        let mut reader =
            Reader { source: source.as_bytes(), framework, at: 0, unclosed: 0, found: Self::default() };
        reader.markup();
        reader.found
    }
}

/// 式の言語。TypeScript は JavaScript も読める。
const EXPRESSION: &str = "TypeScript";

struct Reader<'a> {
    source: &'a [u8],
    framework: Framework,
    at: usize,
    unclosed: usize,
    found: Component,
}

impl Reader<'_> {
    fn markup(&mut self) {
        while let Some(&c) = self.source.get(self.at) {
            match c {
                b'<' if self.rest().starts_with(b"<!--") => self.at = self.after(self.at + 4, b"-->"),
                b'<' => self.tag(),
                b'{' => self.braces(),
                _ => self.at += 1,
            }
        }
    }

    fn rest(&self) -> &[u8] {
        &self.source[self.at..]
    }

    /// `from` から後の `mark` の、すぐ後。無ければ終わり。
    fn after(&self, from: usize, mark: &[u8]) -> usize {
        find(self.source, from, mark).map_or(self.source.len(), |at| at + mark.len())
    }

    /// `while_` の間の語を読む。
    fn word(&mut self, while_: impl Fn(u8) -> bool) -> Range<usize> {
        let start = self.at;
        self.at += self.rest().iter().take_while(|c| while_(**c)).count();
        start..self.at
    }

    /// `<` から `>` まで。`<script>` と `<style>` なら、中身も。
    fn tag(&mut self) {
        self.at += 1;
        let name = self.word(|c| c.is_ascii_alphanumeric() || c == b'-');
        if name.is_empty() {
            return;
        }
        let (mut lang, mut is_empty) = (None, false);
        while let Some(&c) = self.source.get(self.at) {
            match c {
                b'>' => {
                    self.at += 1;
                    if !is_empty {
                        self.raw(name, lang);
                    }
                    return;
                }
                // 閉じ忘れ
                b'<' => return,
                b'{' => self.braces(),
                _ if !is_attribute(c) => self.at += 1,
                _ => {
                    let (name, value) = self.attribute();
                    if &self.source[name] == b"lang" {
                        lang = Some(value);
                    }
                }
            }
            is_empty = c == b'/';
        }
    }

    /// 名前と値。名前の 1 字目を見ている。
    fn attribute(&mut self) -> (Range<usize>, Range<usize>) {
        let name = self.word(is_attribute);
        let before = self.at;
        self.word(|c| c.is_ascii_whitespace());
        if self.source.get(self.at) != Some(&b'=') {
            self.at = before;
            return (name, before..before);
        }
        self.at += 1;
        self.word(|c| c.is_ascii_whitespace());
        let Some(&quote @ (b'"' | b'\'')) = self.source.get(self.at) else {
            let value = self.word(is_attribute);
            return (name, value);
        };
        self.at += 1;
        let start = self.at;
        while let Some(&c) = self.source.get(self.at).filter(|c| **c != quote) {
            if c == b'{' && self.framework == Framework::Svelte { self.braces() } else { self.at += 1 }
        }
        let value = start..self.at;
        self.at = (self.at + 1).min(self.source.len());
        if self.framework == Framework::Vue && is_directive(&self.source[name.clone()]) {
            let words: &[&[u8]] = if &self.source[name.clone()] == b"v-for" { &[b"in", b"of"] } else { &[] };
            self.code(value.clone(), words);
        }
        (name, value)
    }

    /// `<script>` か `<style>` の中身。
    fn raw(&mut self, name: Range<usize>, lang: Option<Range<usize>>) {
        let lang = lang.map(|lang| &self.source[lang]);
        let (end, language): (&[u8], _) = match &self.source[name] {
            b"script" => (b"</script", script(lang)),
            b"style" => (b"</style", style(lang)),
            _ => return,
        };
        // `</scripture` は終わりではない
        let mut body = self.at..self.at;
        loop {
            body.end = find(self.source, body.end, end).unwrap_or(self.source.len());
            if !self.source.get(body.end + end.len()).is_some_and(|c| is_name(*c)) {
                break;
            }
            body.end += end.len();
        }
        self.at = body.end;
        if let Some(language) = language {
            self.push(body, Kind::Code(language));
        }
    }

    /// `{` を見ている。式が閉じていれば、その後まで進む。
    fn braces(&mut self) {
        let (from, width) = match self.framework {
            Framework::Vue if !self.rest().starts_with(b"{{") => return self.at += 1,
            Framework::Vue => (self.at + 2, 2),
            Framework::Svelte => (self.at + 1, 1),
        };
        let end = if self.unclosed > UNCLOSED_MAX {
            None
        } else {
            let near = &self.source[..self.source.len().min(from + EXPRESSION_BYTES)];
            closing(near, from, self.framework)
        };
        let Some(end) = end else {
            self.unclosed += 1;
            return self.at = from;
        };
        self.push(self.at..from, Kind::Brace);
        match self.framework {
            Framework::Vue => self.code(from..end, &[]),
            Framework::Svelte => self.command(from..end),
        }
        self.push(end..end + width, Kind::Brace);
        if self.source[from..end].iter().any(|c| b"<>\"'=&/ \t\r\n".contains(c)) {
            self.found.hidden.push(from..end);
        }
        self.at = end + width;
    }

    /// Svelte の `{…}` の中。`#each` などの命令なら、その語と式に分ける。
    fn command(&mut self, inside: Range<usize>) {
        let source = &self.source[inside.clone()];
        let letters = |from: usize| source[from..].iter().take_while(|c| c.is_ascii_alphabetic()).count();
        let mut len = match source.first() {
            Some(b'#' | b':' | b'@' | b'/') => 1 + letters(1),
            _ => 0,
        };
        // `{/* 注釈 */}` や `{/a/.test(b)}` は式
        if len <= 1 || source[0] == b'/' && !source[len..].trim_ascii().is_empty() {
            return self.code(inside, &[]);
        }
        let words: &[&[u8]] = match &source[1..len] {
            b"each" => &[b"as"],
            b"await" => &[b"then", b"catch"],
            _ => &[],
        };
        let else_if: &[u8] = b":else if";
        if source.starts_with(else_if) && !source.get(else_if.len()).is_some_and(|c| is_name(*c)) {
            len = b":else if".len();
        }
        let after = inside.start + len;
        self.push(inside.start..after, Kind::Keyword);
        self.code(after..inside.end, words);
    }

    /// 式。`words` のどれかが初めて出てくる所で、2 つに分ける。
    fn code(&mut self, range: Range<usize>, words: &[&[u8]]) {
        let Some(word) = separator(&self.source[..range.end], range.start, words) else {
            return self.push(range, Kind::Code(EXPRESSION));
        };
        self.push(range.start..word.start, Kind::Code(EXPRESSION));
        self.push(word.clone(), Kind::Keyword);
        self.push(word.end..range.end, Kind::Code(EXPRESSION));
    }

    fn push(&mut self, range: Range<usize>, kind: Kind) {
        if !self.source[range.clone()].trim_ascii().is_empty() {
            self.found.parts.push((range, kind));
        }
    }
}

fn find(source: &[u8], from: usize, mark: &[u8]) -> Option<usize> {
    let from = from.min(source.len());
    source[from..].windows(mark.len()).position(|w| w.eq_ignore_ascii_case(mark)).map(|at| from + at)
}

/// 属性の名前と、引用符の無い値に使える字。
fn is_attribute(c: u8) -> bool {
    !c.is_ascii_whitespace() && !b"=<>\"'/{".contains(&c)
}

/// タグや変数の名前の続きに使える字。
fn is_name(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'$') || !c.is_ascii()
}

fn is_directive(name: &[u8]) -> bool {
    matches!(name.first(), Some(b':' | b'@' | b'#')) || name.starts_with(b"v-")
}

/// 字下げで書くもの (`sass` など) は、どの文法でも読めない。
fn style(lang: Option<&[u8]>) -> Option<&'static str> {
    match lang {
        None | Some(b"css" | b"postcss") => Some("CSS"),
        Some(b"scss") => Some("SCSS"),
        Some(b"less") => Some("Less"),
        Some(_) => None,
    }
}

fn script(lang: Option<&[u8]>) -> Option<&'static str> {
    match lang {
        None | Some(b"js" | b"jsx" | b"javascript") => Some("JavaScript"),
        Some(b"ts" | b"typescript") => Some("TypeScript"),
        Some(b"tsx") => Some("TSX"),
        Some(_) => None,
    }
}

/// `at` にある引用符の、閉じる所。1 行で閉じなければ、その行の終わり。
fn string_end(source: &[u8], at: usize) -> usize {
    let mut i = at + 1;
    while i < source.len() && source[i] != source[at] && source[i] != b'\n' {
        i += if source[i] == b'\\' { 2 } else { 1 };
    }
    i.min(source.len())
}

/// `at` にある `` ` `` の、閉じる所。何行にもわたる。
fn template_end(source: &[u8], at: usize) -> usize {
    let mut i = at + 1;
    while i < source.len() && source[i] != b'`' {
        i += if source[i] == b'\\' { 2 } else { 1 };
    }
    i.min(source.len())
}

/// `at` から注釈が始まるなら、その後。
fn comment_end(source: &[u8], at: usize) -> Option<usize> {
    let mark: &[u8] = match source.get(at..at + 2)? {
        b"//" => b"\n",
        b"/*" => b"*/",
        _ => return None,
    };
    Some(find(source, at + 2, mark).map_or(source.len(), |end| end + mark.len()))
}

/// 式の中には無いもの。文字列の外にあれば、閉じ忘れた式の後ろまで来ている。
fn is_markup(rest: &[u8]) -> bool {
    match rest {
        [b'<', b'/', ..] | [b'<', b'!', b'-', b'-', ..] => true,
        [b'{', b'#' | b':' | b'/' | b'@', c, ..] => c.is_ascii_alphabetic(),
        _ => false,
    }
}

/// `at` にある `/` から、正規表現が始まりうるか。値の後なら割り算。
fn may_be_regex(source: &[u8], from: usize, at: usize) -> bool {
    let Some(before) = source[from..at].trim_ascii_end().last() else {
        // `{/if}`
        let rest = &source[at + 1..];
        let name = rest.iter().take_while(|c| c.is_ascii_alphabetic()).count();
        return rest[name..].trim_ascii_start().first() != Some(&b'}');
    };
    b"(,=:!&|?{[;~+-*%<>".contains(before)
}

/// `at` にある `/` から始まる正規表現の、終わりの `/`。その行に無ければ、`Err` で行の終わり。
fn regex_end(source: &[u8], at: usize) -> Result<usize, usize> {
    let (mut i, mut is_in_class) = (at + 1, false);
    while i < source.len() && source[i] != b'\n' {
        match source[i] {
            b'\\' => i += 1,
            b'[' => is_in_class = true,
            b']' => is_in_class = false,
            b'/' if !is_in_class => return Ok(i),
            _ => {}
        }
        i += 1;
    }
    Err(i)
}

/// `from` の手前で開いた `{` か `{{` の、閉じる所。文字列と注釈と正規表現の中のかっこは数えない。
fn closing(source: &[u8], from: usize, framework: Framework) -> Option<usize> {
    let mut open = vec![b'{'];
    let (mut at, mut no_regex_until) = (from, 0);
    while let Some(&c) = source.get(at) {
        let (is_in_template, rest) = (open.last() == Some(&b'`'), &source[at..]);
        match c {
            b'\\' => at += 1,
            b'`' if is_in_template => drop(open.pop()),
            b'$' if is_in_template && rest.starts_with(b"${") => {
                open.push(b'{');
                at += 1;
            }
            _ if is_in_template => {}
            _ if is_markup(rest) => return None,
            // Vue は、かっこの組を見ずに、初めの `}}` で終える
            b'{' if framework == Framework::Vue && rest.starts_with(b"{{") => return None,
            b'}' if framework == Framework::Vue && rest.starts_with(b"}}") => return Some(at),
            b'`' | b'{' => open.push(c),
            b'}' if open.len() > 1 => drop(open.pop()),
            b'}' if framework == Framework::Svelte => return Some(at),
            b'"' | b'\'' => at = string_end(source, at),
            b'/' => {
                if let Some(end) = comment_end(source, at) {
                    at = end - 1;
                } else if at >= no_regex_until && may_be_regex(source, from, at) {
                    match regex_end(source, at) {
                        Ok(end) => at = end,
                        Err(end) => no_regex_until = end,
                    }
                }
            }
            _ => {}
        }
        at += 1;
    }
    None
}

/// `from` から後で、かっこにも文字列にも入っていない、初めの `words`。
fn separator(source: &[u8], from: usize, words: &[&[u8]]) -> Option<Range<usize>> {
    let mut depth = 0usize;
    let mut at = from;
    while !words.is_empty() && at < source.len() {
        match source[at] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b'"' | b'\'' => at = string_end(source, at),
            b'`' => at = template_end(source, at),
            c if c.is_ascii_whitespace() && depth == 0 => {
                let rest = &source[at + 1..];
                let is_end = |c: Option<&u8>| c.is_none_or(|c| c.is_ascii_whitespace() || b"{[(".contains(c));
                let is_here = |w: &&&[u8]| rest.starts_with(w) && is_end(rest.get(w.len()));
                if let Some(word) = words.iter().find(is_here) {
                    return Some(at + 1..at + 1 + word.len());
                }
            }
            _ => {}
        }
        at += 1;
    }
    None
}

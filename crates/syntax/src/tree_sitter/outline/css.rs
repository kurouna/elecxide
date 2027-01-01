//! CSS と SCSS と Less と Sass の見出し。`{` の前の文字か、深く字下げした行の前の行が、そのまま名前になる。
//!
//! SCSS と Less は CSS の文法で読んでいる。`&-item` や `%placeholder` は誤りになるので、木には頼らない。

use std::ops::Range;

use ::tree_sitter::Node;
use style::Face;
use text::Text;

use super::Pace;
use crate::outline::{Symbol, nested, shown_name};

/// 名前を持たない、SCSS の制御の文。中の規則は、外側の規則の中とみなす。
const CONTROLS: &[&str] = &["@if", "@else", "@each", "@for", "@while", "@include"];
/// Sass の `@` の文が、ここでは終われない語。次の行に続く。
const UNFINISHED: &str = "@if @each @for @while @include @mixin @function @media if from through to in and or not with \
                          == != < > <= >= + - * / %";
/// Sass の、中身を持たない文。深く字下げした次の行は、文の続き。
const BODILESS: &[&str] = &["@return", "@use", "@forward", "@import", "@extend", "@debug", "@warn", "@error"];
const KEYFRAMES: &str = "keyframes";
const ADDRESS: &str = "url(";
/// 閉じるかっこを探すバイト数。
const NEAR_BYTES: usize = 1000;

pub fn css(_: Node<'_>, text: &Text, cancelled: &dyn Fn() -> bool) -> Option<Vec<Symbol>> {
    outline(&text.slice(0..text.len()), false, cancelled)
}

/// Less も。行の終わりまでの注釈と、名前の中の式 (`#{$a}` と `@{a}`) がある。
pub fn scss(_: Node<'_>, text: &Text, cancelled: &dyn Fn() -> bool) -> Option<Vec<Symbol>> {
    outline(&text.slice(0..text.len()), true, cancelled)
}

fn outline(source: &str, is_scss: bool, cancelled: &dyn Fn() -> bool) -> Option<Vec<Symbol>> {
    let mut symbols: Vec<Symbol> = Vec::new();
    // 開いている `{` ごとの、それが中身になる規則と、いちばん内側の規則
    let mut open: Vec<(Option<usize>, Option<usize>)> = Vec::new();
    // 注釈を除いた、`{` の前の文字と、その中の閉じていない `(` の数と、始まり
    let (mut before, mut depth, mut start) = (String::new(), 0, None);
    let (mut at, mut pace) = (0, Pace::new(cancelled));
    while let Some(c) = source[at..].chars().next() {
        if pace.is_cancelled() {
            return None;
        }
        let rest = &source[at..];
        let len = if rest.starts_with("/*") {
            before.push(' ');
            at += comment(rest).unwrap_or(rest.len());
            continue;
        } else if is_scss && rest.starts_with("//") {
            at += rest.find('\n').unwrap_or(rest.len());
            continue;
        } else {
            piece(rest, c, is_scss)
        };
        // Less は、引数を `;` でも区切る
        let is_inside = c == ';' && depth > 0 && closes(&rest[1..]);
        if !matches!(c, '{' | '}' | ';') || is_inside {
            if !c.is_whitespace() {
                start.get_or_insert(at);
            }
            before += &rest[..len];
            depth += bracket(&rest[..len]);
            at += len;
            continue;
        }
        // 見せる名前は途中で切れるので、見分けるのには使わない
        let full = std::mem::take(&mut before).split_whitespace().collect::<Vec<_>>().join(" ");
        let (name, from) = (shown_name(&full), start.take());
        (at, depth) = (at + len, 0);
        match c {
            '{' => {
                let outer = open.last().and_then(|(_, inner)| *inner);
                let is_rule = is_rule(&full, outer.map(|i| symbols[i].name.as_str()));
                let own = from.filter(|_| is_rule).map(|from| {
                    let range = from..source.len();
                    symbols.push(Symbol { name, kind: "rule", face: Face::Tag, range, depth: 0 });
                    symbols.len() - 1
                });
                open.push((own, own.or(outer)));
            }
            '}' => {
                if let Some((Some(i), _)) = open.pop() {
                    symbols[i].range.end = at;
                }
            }
            _ => {}
        }
    }
    Some(nested(symbols))
}

/// 字下げで書く Sass。より深い行が続く行が、規則になる。
pub fn sass(_: Node<'_>, text: &Text, cancelled: &dyn Fn() -> bool) -> Option<Vec<Symbol>> {
    let source = text.slice(0..text.len());
    let mut symbols: Vec<Symbol> = Vec::new();
    // 中にいる行の字下げと、それが規則なら、その番号
    let mut open: Vec<(usize, Option<usize>)> = Vec::new();
    let mut last: Option<Line> = None;
    // 読み終えた行の終わり。中身は、字下げが戻る手前の行まで
    let mut ended = 0;
    let close = |symbols: &mut [Symbol], i: Option<usize>, end| {
        i.into_iter().for_each(|i| symbols[i].range.end = end);
    };
    for (i, line) in lines(&source, cancelled)?.into_iter().enumerate() {
        if cancelled() {
            return None;
        }
        let end = line.range.end;
        let before_it = std::mem::replace(&mut ended, end);
        // 開いたかっこは、字下げによらず、閉じる行まで続く
        let goes_on = |s: &&mut Line| i <= s.closed || (s.is_unfinished() && s.indent <= line.indent);
        if let Some(before) = last.as_mut().filter(goes_on) {
            before.words.push(' ');
            before.words += &line.words;
            before.closed = before.closed.max(line.closed);
            continue;
        }
        if let Some(outer) = last.take().filter(|s| s.indent < line.indent) {
            let rule = outer.rule(&symbols, &open);
            open.push((outer.indent, rule.is_some().then_some(symbols.len())));
            symbols.extend(rule);
        }
        while let Some((_, rule)) = open.pop_if(|(outer, _)| *outer >= line.indent) {
            close(&mut symbols, rule, before_it);
        }
        last = Some(line);
    }
    open.into_iter().for_each(|(_, rule)| close(&mut symbols, rule, ended));
    Some(nested(symbols))
}

/// 注釈と空の行を除いた、Sass の行。
fn lines(source: &str, cancelled: &dyn Fn() -> bool) -> Option<Vec<Line>> {
    let mut lines: Vec<Line> = Vec::new();
    // 開いているかっこの、ある行
    let mut open: Vec<usize> = Vec::new();
    // 中にいる注釈の字下げ
    let mut comment = None;
    let (mut at, mut pace) = (0, Pace::new(cancelled));
    for line in source.split_inclusive('\n') {
        let indent = line.len() - line.trim_start().len();
        let start = at + indent;
        at += line.len();
        let body = line.trim();
        if body.is_empty() || comment.is_some_and(|outer| indent > outer) {
            continue;
        }
        let (words, is_open) = without_comments(body, &mut pace)?;
        comment = (is_open && words.trim().is_empty()).then_some(indent);
        let words = words.trim();
        if words.is_empty() {
            continue;
        }
        let i = lines.len();
        lines.push(Line { words: words.to_owned(), indent, range: start..start + body.len(), closed: 0 });
        let mut at = 0;
        while let Some(c) = words[at..].chars().next() {
            if pace.is_cancelled() {
                return None;
            }
            let rest = &words[at..];
            let len = piece(rest, c, true);
            if c == '[' || bracket(&rest[..len]) > 0 {
                open.push(i);
            }
            if matches!(c, ')' | ']')
                && let Some(from) = open.pop().filter(|from| *from < i)
            {
                lines[from].closed = i;
            }
            at += len;
        }
    }
    Some(lines)
}

/// Sass の行。続きの行をつなぐと、1 つの文になる。
struct Line {
    words: String,
    indent: usize,
    range: Range<usize>,
    /// 開いたかっこを閉じる行の番号。そこまでは、この文の続き。その行で閉じれば 0。
    closed: usize,
}

impl Line {
    /// 次の行に続くか。
    fn is_unfinished(&self) -> bool {
        let last = self.words.rsplit(char::is_whitespace).next().unwrap_or_default();
        let is_cut = || UNFINISHED.split_whitespace().any(|word| word == last);
        self.words.ends_with(',') || (self.words.starts_with('@') && is_cut())
    }

    /// 中身のある文が規則なら、その見出し。終わりは、中身を読み終えてから決める。
    fn rule(&self, symbols: &[Symbol], open: &[(usize, Option<usize>)]) -> Option<Symbol> {
        let full = self.words.split_whitespace().collect::<Vec<_>>().join(" ");
        let outer = open.iter().rev().find_map(|(_, i)| *i).map(|i| symbols[i].name.as_str());
        // `+box` は `@include`。`+ .b` は、隣を選ぶセレクター
        let is_include =
            full.strip_prefix('+').is_some_and(|rest| !rest.starts_with([' ', '.', '#', '&', '[', ':']));
        let word = full.split([' ', '(']).next().unwrap_or_default();
        let is_bodiless = BODILESS.contains(&word) || full.starts_with(['$', ')', ']']);
        let is_rule = !is_include && !is_bodiless && is_rule(&full, outer);
        let range = self.range.start..self.range.start;
        is_rule.then(|| Symbol { name: shown_name(&full), kind: "rule", face: Face::Tag, range, depth: 0 })
    }
}

/// 1 行から注釈を除く。閉じていない注釈で終わるかも返す。取り消されたら `None`。
fn without_comments(line: &str, pace: &mut Pace<'_>) -> Option<(String, bool)> {
    let (mut words, mut at) = (String::new(), 0);
    while let Some(c) = line[at..].chars().next() {
        if pace.is_cancelled() {
            return None;
        }
        let rest = &line[at..];
        if rest.starts_with("//") {
            return Some((words, true));
        }
        if rest.starts_with("/*") {
            let Some(len) = comment(rest) else { return Some((words, true)) };
            words.push(' ');
            at += len;
            continue;
        }
        let len = piece(rest, c, true);
        words += &rest[..len];
        at += len;
    }
    Some((words, false))
}

/// `/*` で始まる注釈の長さ。閉じていなければ `None`。
fn comment(rest: &str) -> Option<usize> {
    rest[2..].find("*/").map(|end| end + 4)
}

/// `c` で始まる、ひとまとまりの長さ。中の記号は、構文ではない。
fn piece(rest: &str, c: char, is_scss: bool) -> usize {
    if is_scss && (rest.starts_with("#{") || rest.starts_with("@{")) {
        return expression(rest);
    }
    match c {
        '"' | '\'' => string(rest, c),
        '\\' => 1 + rest[1..].chars().next().map_or(0, char::len_utf8),
        // 名前は丸ごと読む。`curl(` の途中から `url(` と読まない
        _ if is_name(c) => match rest.find(|c| !is_name(c)) {
            Some(len) if len + 1 == ADDRESS.len() && is_address(rest) => address(rest, is_scss),
            len => len.unwrap_or(rest.len()),
        },
        _ => c.len_utf8(),
    }
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_') || !c.is_ascii() && !c.is_whitespace()
}

/// 引用符の無い所番地を書ける、`url(` で始まるか。
fn is_address(s: &str) -> bool {
    s.as_bytes().get(..ADDRESS.len()).is_some_and(|head| head.eq_ignore_ascii_case(ADDRESS.as_bytes()))
}

/// `piece` が `(` を開くなら 1、閉じるなら -1。
fn bracket(piece: &str) -> i32 {
    i32::from(piece == "(" || is_address(piece)) - i32::from(piece == ")")
}

/// 中身のある文が、並べる規則か。`outer` は、外側の規則の名前。
fn is_rule(full: &str, outer: Option<&str>) -> bool {
    let word = full.split([' ', '(']).next().unwrap_or_default();
    !is_step(full) && !outer.is_some_and(is_keyframes) && !CONTROLS.contains(&word) && !is_value(full)
}

/// `@keyframes` か、`@-webkit-keyframes` のように作者の名の付いたもの。
fn is_keyframes(name: &str) -> bool {
    name.split(' ').next().is_some_and(|word| word.starts_with('@') && word.ends_with(KEYFRAMES))
}

/// 動きの段 (`from` や `0%, 50%`)。
fn is_step(name: &str) -> bool {
    name.split(',').map(str::trim).all(|part| part.ends_with('%') || part == "from" || part == "to")
}

/// 値をまとめて書いただけのもの (`font: { family: a }` と `margin: auto { bottom: 0 }`) か、規則を引数に渡す所
/// (`.a({` と `each(@b, {`) か、規則を入れた変数 (`@a: {`)。
fn is_value(name: &str) -> bool {
    let property = name.split(|c: char| !c.is_alphanumeric() && c != '-').next().unwrap_or_default();
    let after = &name[property.len()..];
    (!property.is_empty() && after.starts_with(": ")) || name.ends_with(':') || open_brackets(name) > 0
}

/// 閉じていない `(` の数。
fn open_brackets(s: &str) -> i32 {
    let (mut at, mut depth) = (0, 0);
    while let Some(c) = s[at..].chars().next() {
        let len = piece(&s[at..], c, true);
        depth += bracket(&s[at..at + len]);
        at += len;
    }
    depth
}

/// 中身の `{` や `}` より前に、`)` があるか。書きかけで閉じていないかっこに、後ろの規則を入れないため、遠くは見ない。
fn closes(rest: &str) -> bool {
    rest.bytes().take(NEAR_BYTES).find(|b| b"(){}".contains(b)) == Some(b')')
}

/// `#{` か `@{` で始まる式の長さ。閉じていなければ、その行の終わりまで。
fn expression(rest: &str) -> usize {
    let (mut at, mut depth) = (1, 0);
    while let Some(c) = rest[at..].chars().next() {
        match c {
            '\n' => return at,
            '"' | '\'' => {
                at += string(&rest[at..], c);
                continue;
            }
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        at += c.len_utf8();
        if depth == 0 {
            return at;
        }
    }
    at
}

/// `quote` で始まる文字列の長さ。閉じていなければ、その行の終わりまで。
fn string(rest: &str, quote: char) -> usize {
    let mut is_escaped = false;
    for (i, c) in rest.char_indices().skip(1) {
        if c == '\n' && !is_escaped {
            return i;
        }
        if c == quote && !is_escaped {
            return i + 1;
        }
        is_escaped = c == '\\' && !is_escaped;
    }
    rest.len()
}

/// `url(` から `)` までの長さ。引用符で囲んでいれば、ふつうの文字列として読めるので、`url(` だけ。
fn address(rest: &str, is_scss: bool) -> usize {
    let mut at = ADDRESS.len();
    if rest[at..].trim_start().starts_with(['"', '\'']) {
        return at;
    }
    while let Some(c) = rest[at..].chars().next().filter(|c| !matches!(c, ')' | '\n')) {
        let is_expression = is_scss && (rest[at..].starts_with("#{") || rest[at..].starts_with("@{"));
        at += if is_expression { expression(&rest[at..]) } else { c.len_utf8() };
    }
    at
}

//! CSS と SCSS と Less の見出し。`{` の前の文字が、そのまま名前になる。
//!
//! SCSS と Less は CSS の文法で読んでいる。`&-item` や `%placeholder` は誤りになるので、木には頼らない。

use ::tree_sitter::Node;
use style::Face;
use text::Text;

use crate::outline::{Symbol, nested, shown_name};

/// 名前を持たない、SCSS の制御の文。中の規則は、外側の規則の中とみなす。
const CONTROLS: &[&str] = &["@if", "@else", "@each", "@for", "@while", "@include"];
const KEYFRAMES: &str = "keyframes";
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
    // 開いている `{` と、それが中身になる規則
    let mut open: Vec<Option<usize>> = Vec::new();
    // 注釈を除いた、`{` の前の文字と、その始まり
    let (mut before, mut start) = (String::new(), None);
    let mut at = 0;
    while let Some(c) = source[at..].chars().next() {
        let rest = &source[at..];
        let len = if rest.starts_with("/*") {
            before.push(' ');
            at += rest.find("*/").map_or(rest.len(), |end| end + 2);
            continue;
        } else if is_scss && rest.starts_with("//") {
            at += rest.find('\n').unwrap_or(rest.len());
            continue;
        } else if is_scss && (rest.starts_with("#{") || rest.starts_with("@{")) {
            expression(rest)
        } else if rest.starts_with("url(") {
            address(rest, is_scss)
        } else {
            match c {
                '"' | '\'' => string(rest, c),
                '\\' => 1 + rest[1..].chars().next().map_or(0, char::len_utf8),
                _ => c.len_utf8(),
            }
        };
        // Less は、引数を `;` でも区切る
        let is_inside = c == ';' && open_brackets(&before) > 0 && closes(&rest[1..]);
        if !matches!(c, '{' | '}' | ';') || is_inside {
            if !c.is_whitespace() {
                start.get_or_insert(at);
            }
            before += &rest[..len];
            at += len;
            continue;
        }
        if cancelled() {
            return None;
        }
        // 見せる名前は途中で切れるので、見分けるのには使わない
        let full = std::mem::take(&mut before).split_whitespace().collect::<Vec<_>>().join(" ");
        let (name, from) = (shown_name(&full), start.take());
        at += len;
        match c {
            '{' => {
                let outer = open.iter().rev().find_map(|i| *i);
                let is_step = is_step(&full) || outer.is_some_and(|i| is_keyframes(&symbols[i].name));
                let word = full.split([' ', '(']).next().unwrap_or_default();
                let is_rule = !is_step && !CONTROLS.contains(&word) && !is_value(&full);
                open.push(from.filter(|_| is_rule).map(|from| {
                    let range = from..source.len();
                    symbols.push(Symbol { name, kind: "rule", face: Face::Tag, range, depth: 0 });
                    symbols.len() - 1
                }));
            }
            '}' => {
                if let Some(Some(i)) = open.pop() {
                    symbols[i].range.end = at;
                }
            }
            _ => {}
        }
    }
    Some(nested(symbols))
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
        depth += i32::from(c == '(') - i32::from(c == ')');
        at += if matches!(c, '"' | '\'') { string(&s[at..], c) } else { c.len_utf8() };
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
    const OPEN: usize = "url(".len();
    if rest[OPEN..].trim_start().starts_with(['"', '\'']) {
        return OPEN;
    }
    let mut at = OPEN;
    while let Some(c) = rest[at..].chars().next().filter(|c| !matches!(c, ')' | '\n')) {
        let is_expression = is_scss && (rest[at..].starts_with("#{") || rest[at..].starts_with("@{"));
        at += if is_expression { expression(&rest[at..]) } else { c.len_utf8() };
    }
    at
}

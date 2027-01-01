//! Swift の見出し。文法は字句だけなので、かっこを自分で数えて、宣言の中身がどこまでかを見分ける。

use std::borrow::Cow;
use std::ops::Range;

use ::tree_sitter::Node;
use style::Face;
use text::Text;

use crate::outline::{Symbol, nested, shown_name};

/// 型の宣言の予約語と、見出しの種類。
const TYPES: &[(&str, &str)] = &[
    ("class", "class"),
    ("actor", "class"),
    ("struct", "struct"),
    ("enum", "enum"),
    ("protocol", "interface"),
    ("extension", "impl"),
    (ALIAS, "type"),
    (ASSOCIATED, "type"),
];
/// 中身の無い型の宣言。
const ALIAS: &str = "typealias";
const ASSOCIATED: &str = "associatedtype";
/// 名前の無い宣言。予約語が名前になる。
const NAMELESS: &[&str] = &["init", "deinit", "subscript"];
/// この後の `var` は、条件の中にある。
const CONDITIONS: &[&str] = &["if", "guard", "while", "for", "await", "case", ","];

pub fn outline(root: Node<'_>, text: &Text, cancelled: &dyn Fn() -> bool) -> Option<Vec<Symbol>> {
    let mut reader = Reader { text, symbols: Vec::new(), open: Vec::new(), begun: None };
    let mut lines = root.walk();
    for line in root.children(&mut lines) {
        if cancelled() {
            return None;
        }
        // 改行の無い終わりの行は、根のすぐ下に並ぶ
        if line.kind() != "line" {
            reader.line(&std::iter::successors(Some(line), Node::next_sibling).collect::<Vec<_>>());
            break;
        }
        let mut tokens = line.walk();
        reader.line(&line.children(&mut tokens).collect::<Vec<_>>());
    }
    // 書きかけで閉じていない中身は、本文の終わりまで
    for symbol in reader.open.iter().filter_map(|(_, symbol)| *symbol) {
        reader.symbols[symbol].range.end = text.len();
    }
    Some(nested(reader.symbols))
}

struct Reader<'a> {
    text: &'a Text,
    symbols: Vec<Symbol>,
    /// 開いているかっこと、それが中身になる宣言 (`symbols` の番号)。
    open: Vec<(char, Option<usize>)>,
    /// 中身の `{` を待っている宣言と、始まったときに開いていたかっこの数。
    begun: Option<(usize, usize)>,
}

impl<'a> Reader<'a> {
    fn line(&mut self, tokens: &[Node<'_>]) {
        for (i, token) in tokens.iter().enumerate() {
            if let Some((kind, face, name)) = self.declared(tokens, i) {
                let has_body = ![ALIAS, ASSOCIATED].contains(&&*self.word(token));
                self.begun = has_body.then_some((self.symbols.len(), self.open.len()));
                let range = token.start_byte()..name.end;
                let name = shown_name(&self.text.slice(name));
                self.symbols.push(Symbol { name, kind, face, range, depth: 0 });
            }
            self.count(token);
        }
    }

    /// `tokens[i]` から始まる宣言の、種類と色と名前。
    fn declared(&self, tokens: &[Node<'_>], i: usize) -> Option<(&'static str, Face, Range<usize>)> {
        let token = &tokens[i];
        let before = i.checked_sub(1).map(|i| self.word(&tokens[i])).unwrap_or_default();
        if before == "import" {
            return None;
        }
        let next = tokens.get(i + 1);
        let after = next.filter(|name| matches!(name.kind(), "type" | "identifier"));
        if token.kind() == "definition" {
            let name = token.child_by_field_name("name")?;
            let mut range = name.byte_range();
            // `==<T>(` の `<` は、型の引数の始まり
            let has_types = name.kind() == "operator" && next.is_some_and(|next| next.kind() != "(");
            if has_types && range.len() > 1 && self.text.slice(range.clone()).ends_with('<') {
                range.end -= 1;
            }
            return Some(("fn", Face::Function, range));
        }
        if token.kind() != "keyword" {
            return None;
        }
        let word = self.word(token);
        // 大文字で始まる名前は、文法が型として読む
        if word == "func" {
            return Some(("fn", Face::Function, after?.byte_range()));
        }
        // 引数の名前には、予約語も使える。閉じ忘れたかっこの後の宣言は、中身があるので見分けられる
        let is_label =
            self.open.last().is_some_and(|(open, _)| *open != '{') && !self.has_body(&tokens[i + 1..]);
        if is_label {
            return None;
        }
        if NAMELESS.contains(&&*word) {
            // `names: named(init)` のように、名前として書くことがある
            let begins = |next: &Node<'_>| matches!(&*self.word(next), "(" | "{" | "<" | "?" | "!");
            return next.is_some_and(begins).then(|| ("fn", Face::Function, token.byte_range()));
        }
        if word == "var" && !CONDITIONS.contains(&&*before) && self.has_body(&tokens[i + 1..]) {
            // 予約語も名前になるので、型の前の `:` で確かめる
            tokens.get(i + 2).filter(|colon| colon.kind() == ":")?;
            let name = next.filter(|name| matches!(name.kind(), "type" | "identifier" | "keyword"))?;
            return Some(("property", Face::Property, name.byte_range()));
        }
        let (_, kind) = TYPES.iter().find(|(known, _)| *known == word)?;
        let first = after?;
        // `extension Foo.Bar` は、点の後も名前
        let end = tokens[i + 1..]
            .windows(2)
            .take_while(|pair| {
                pair[0].end_byte() == pair[1].start_byte()
                    && matches!(pair[1].kind(), "type" | "identifier" | "member" | ".")
            })
            .last()
            .map_or(first.end_byte(), |pair| pair[1].end_byte());
        Some((kind, Face::Type, first.start_byte()..end))
    }

    /// 宣言の始まりの後に、中身の `{` があるか。`=` が先にあれば、値を入れた変数。
    fn has_body(&self, tokens: &[Node<'_>]) -> bool {
        let mut depth = 0;
        for token in tokens {
            match token.kind() {
                "(" | "[" => depth += 1,
                ")" | "]" if depth > 0 => depth -= 1,
                ")" | "]" | "}" | ";" => return false,
                "{" if depth == 0 => return true,
                "operator" if depth == 0 && self.word(token) == "=" => return false,
                _ => {}
            }
        }
        false
    }

    fn count(&mut self, token: &Node<'_>) {
        let open = match token.kind() {
            "(" | "interpolation_start" | "call" => '(',
            "member" if token.child_by_field_name("call").is_some() => '(',
            "[" => '[',
            "{" => {
                let depth = self.open.len();
                let body = self.begun.take_if(|(_, began)| *began == depth);
                self.open.push(('{', body.map(|(symbol, _)| symbol)));
                return;
            }
            ")" | "interpolation_end" => return self.close('(', token.end_byte()),
            "]" => return self.close('[', token.end_byte()),
            "}" => return self.close('{', token.end_byte()),
            _ => return,
        };
        self.open.push((open, None));
    }

    /// 書きかけで合わないかっこは、`}` が来たら、その中にあったことにして捨てる。
    fn close(&mut self, open: char, end: usize) {
        let at = match open {
            '{' => self.open.iter().rposition(|(c, _)| *c == '{'),
            _ => self.open.len().checked_sub(1).filter(|i| self.open[*i].0 == open),
        };
        let Some(at) = at else { return };
        if let Some(symbol) = self.open[at].1 {
            self.symbols[symbol].range.end = end;
        }
        self.open.truncate(at);
        self.begun.take_if(|(_, began)| *began > at);
    }

    fn word(&self, token: &Node<'_>) -> Cow<'a, str> {
        let range = token.byte_range();
        // 予約語と記号だけを比べるので、長い注釈や文字列は取り出さない
        if range.len() > ASSOCIATED.len() { Cow::Borrowed("") } else { self.text.slice(range) }
    }
}

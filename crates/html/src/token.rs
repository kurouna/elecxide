//! 本文を、タグと文字に切る。どの切り方も前へ進むだけで、読み返さない。

use std::borrow::Cow;

use memchr::memchr;

use crate::entity;
use crate::space::Space;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token<'a> {
    /// 文字参照を戻した文字。
    Text(Cow<'a, str>),
    /// 中を HTML として読まない要素の、見せない中身。
    Raw(&'a str),
    Start(Tag<'a>),
    /// 閉じる要素の名前。
    End(Cow<'a, str>),
    /// `>` の無いまま本文が終わったタグ。ブラウザは見せない。
    Unfinished(&'a str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag<'a> {
    /// 小文字にそろえた名前。
    pub name: Cow<'a, str>,
    /// `/>` で終わる。HTML の要素では、何も閉じない。
    pub has_slash: bool,
    attributes: &'a str,
}

impl Tag<'_> {
    /// 属性の値。値の無い属性は、空の文字。同じ名前が 2 つあれば、先のもの。
    pub fn get(&self, name: &str) -> Option<String> {
        let mut scanner = Scanner::new(self.attributes);
        while let Some((key, value)) = scanner.attribute() {
            if key.eq_ignore_ascii_case(name) {
                return Some(entity::decoded(value, true).into_owned());
            }
        }
        None
    }

    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// 画像のある所。空なら、書いていないのと同じ。
    pub fn source(&self) -> Option<String> {
        self.get("src").map(|source| source.trim().to_owned()).filter(|source| !source.is_empty())
    }
}

/// 本文を頭から切っていく。
///
/// どう切るかは、図や数式の中かで変わる。それは開いている要素を知る側が決めるので、覚えずに `read` で受け取る。
/// `Iterator` として使えば、どこも HTML として切る。
pub struct Tokens<'a> {
    scanner: Scanner<'a>,
    /// 閉じるタグまでを、ただの文字として読む要素。
    raw: Option<(Cow<'a, str>, Raw)>,
}

#[derive(Clone, Copy)]
enum Raw {
    /// 文字参照だけは読む。
    Words,
    Written,
    Hidden,
}

impl<'a> Tokens<'a> {
    pub fn new(source: &'a str) -> Self {
        Self { scanner: Scanner::new(source), raw: None }
    }

    /// 次のものと、その始まり。`space` は、今いる所。
    pub(crate) fn read(&mut self, space: Space) -> Option<(usize, Token<'a>)> {
        if let Some((name, kind)) = self.raw.take() {
            let from = self.scanner.at;
            let text = self.scanner.until_end_of(&name);
            if !text.is_empty() {
                let token = match kind {
                    Raw::Words => Token::Text(entity::decoded(text, false)),
                    Raw::Written => Token::Text(text.into()),
                    Raw::Hidden => Token::Raw(text),
                };
                return Some((from, token));
            }
        }
        loop {
            let from = self.scanner.at;
            let text = self.scanner.until_markup();
            if !text.is_empty() {
                return Some((from, Token::Text(entity::decoded(text, false))));
            }
            if space != Space::Html
                && let Some(text) = self.scanner.characters()
            {
                if text.is_empty() {
                    continue;
                }
                return Some((from + CHARACTERS.len(), Token::Text(text.into())));
            }
            let token = match self.scanner.markup()? {
                Markup::Comment => continue,
                Markup::Start(name) => self.start(name, space),
                Markup::End(name) => self.scanner.finish_tag().map(|_| Token::End(name)),
            };
            let token = token.unwrap_or_else(|| {
                self.scanner.at = self.scanner.source.len();
                Token::Unfinished(&self.scanner.source[from..])
            });
            return Some((from, token));
        }
    }

    fn start(&mut self, name: Cow<'a, str>, space: Space) -> Option<Token<'a>> {
        let from = self.scanner.at;
        let has_slash = self.scanner.finish_tag()?;
        let attributes = &self.scanner.source[from..self.scanner.at - 1];
        if space.holds_html() {
            self.raw = raw_kind(&name).map(|kind| (name.clone(), kind));
        }
        Some(Token::Start(Tag { name, has_slash, attributes }))
    }
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        self.read(Space::Html).map(|(_, token)| token)
    }
}

fn raw_kind(name: &str) -> Option<Raw> {
    match name {
        "script" | "style" | "iframe" | "noembed" | "noframes" | "noscript" => Some(Raw::Hidden),
        "title" | "textarea" => Some(Raw::Words),
        "xmp" => Some(Raw::Written),
        _ => None,
    }
}

enum Markup<'a> {
    /// 注釈と、注釈として読み飛ばす書き方 (`<!DOCTYPE …>`、`<?…>`、`</ …>`)。
    Comment,
    Start(Cow<'a, str>),
    End(Cow<'a, str>),
}

const CHARACTERS: &str = "<![CDATA[";

/// 文字の並びと、読んでいる所。
struct Scanner<'a> {
    source: &'a str,
    at: usize,
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0c)
}

impl<'a> Scanner<'a> {
    fn new(source: &'a str) -> Self {
        Self { source, at: 0 }
    }

    fn rest(&self) -> &'a [u8] {
        &self.source.as_bytes()[self.at..]
    }

    fn peek(&self) -> Option<u8> {
        self.rest().first().copied()
    }

    /// `is_part` の続く間。`is_part` は、ASCII でないものをすべて含むか、どれも含まないこと。
    fn take_while(&mut self, is_part: impl Fn(u8) -> bool) -> &'a str {
        let from = self.at;
        let rest = self.rest();
        self.at += rest.iter().position(|b| !is_part(*b)).unwrap_or(rest.len());
        &self.source[from..self.at]
    }

    /// タグか注釈の始まりまでの文字。始まりにならない `<` は、ただの文字。
    fn until_markup(&mut self) -> &'a str {
        let from = self.at;
        while let Some(found) = memchr(b'<', self.rest()) {
            self.at += found;
            match self.rest() {
                [_, b'!' | b'?', ..] | [_, b'/', _, ..] => return &self.source[from..self.at],
                [_, first, ..] if first.is_ascii_alphabetic() => return &self.source[from..self.at],
                _ => self.at += 1,
            }
        }
        self.at = self.source.len();
        &self.source[from..]
    }

    /// 図か数式の中の、`<![CDATA[` から `]]>` まで。何も読み替えない。
    fn characters(&mut self) -> Option<&'a str> {
        let rest = self.source[self.at..].strip_prefix(CHARACTERS)?;
        let (text, len) = match rest.split_once("]]>") {
            Some((text, _)) => (text, text.len() + "]]>".len()),
            None => (rest, rest.len()),
        };
        self.at += CHARACTERS.len() + len;
        Some(text)
    }

    /// `</name` の前まで。無ければ、終わりまで。
    fn until_end_of(&mut self, name: &str) -> &'a str {
        let from = self.at;
        while let Some(found) = memchr(b'<', self.rest()) {
            self.at += found;
            let close = self.rest().strip_prefix(b"</").and_then(|rest| rest.split_at_checked(name.len()));
            if let Some((found, after)) = close
                && found.eq_ignore_ascii_case(name.as_bytes())
                && after.first().is_some_and(|b| is_space(*b) || matches!(b, b'/' | b'>'))
            {
                return &self.source[from..self.at];
            }
            self.at += 1;
        }
        self.at = self.source.len();
        &self.source[from..]
    }

    /// 始まりの印と名前を読む。`until_markup` の止まった所で呼ぶ。
    fn markup(&mut self) -> Option<Markup<'a>> {
        self.peek()?;
        self.at += 1;
        let is_end = self.peek() == Some(b'/');
        if is_end {
            self.at += 1;
        }
        if !self.peek().is_some_and(|b| b.is_ascii_alphabetic()) {
            self.skip_comment(!is_end && self.rest().starts_with(b"!--"));
            return Some(Markup::Comment);
        }
        let name = self.take_while(|b| !is_space(b) && !matches!(b, b'/' | b'>'));
        let name = if name.bytes().any(|b| b.is_ascii_uppercase()) {
            Cow::Owned(name.to_ascii_lowercase())
        } else {
            Cow::Borrowed(name)
        };
        Some(if is_end { Markup::End(name) } else { Markup::Start(name) })
    }

    /// `<` の次から読む。閉じない注釈は、終わりまで続く。
    fn skip_comment(&mut self, has_dashes: bool) {
        // `<!-->` と `<!--->` は、もう閉じている
        let from = self.at + 1;
        while let Some(found) = memchr(b'>', self.rest()) {
            self.at += found + 1;
            let inside = self.source.as_bytes().get(from..self.at - 1).unwrap_or_default();
            if !has_dashes || inside.ends_with(b"--") || inside.len() > 4 && inside.ends_with(b"--!") {
                return;
            }
        }
        self.at = self.source.len();
    }

    /// タグの終わりの `>` の次へ進む。返すのは、`/>` で終わったか。`>` が無ければ `None`。
    fn finish_tag(&mut self) -> Option<bool> {
        let mut from = self.at;
        while self.attribute().is_some() {
            from = self.at;
        }
        let is_self_closing = self.source[from..self.at].ends_with('/');
        self.peek()?;
        self.at += 1;
        Some(is_self_closing)
    }

    /// 次の属性の、名前と値。
    fn attribute(&mut self) -> Option<(&'a str, &'a str)> {
        self.take_while(|b| is_space(b) || b == b'/');
        if self.peek().is_none_or(|b| b == b'>') {
            return None;
        }
        // 名前の頭の `=` は、名前の一部。必ず先へ進む
        let from = self.at;
        if self.peek() == Some(b'=') {
            self.at += 1;
        }
        self.take_while(|b| !is_space(b) && !matches!(b, b'/' | b'>' | b'='));
        let name = &self.source[from..self.at];
        let after_name = self.at;
        self.take_while(is_space);
        if self.peek() != Some(b'=') {
            self.at = after_name;
            return Some((name, ""));
        }
        self.at += 1;
        self.take_while(is_space);
        Some((name, self.value()))
    }

    fn value(&mut self) -> &'a str {
        let from = self.at;
        // 書いている途中で、閉じる引用符がまだ無ければ、この後の本文が消えないように、引用符の無いものとして読む。
        // その後ろに同じ引用符は無いので、終わりまで探すのは 1 度だけ
        if let Some(quote @ (b'"' | b'\'')) = self.peek()
            && let Some(found) = memchr(quote, &self.rest()[1..])
        {
            self.at += found + 2;
            return &self.source[from + 1..self.at - 1];
        }
        self.take_while(|b| !is_space(b) && b != b'>')
    }
}

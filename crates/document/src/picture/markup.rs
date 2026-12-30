//! XML を、前から順に読む。絵の中身を読むのはここだけにする。読み手が 2 つあると、片方だけが見落とす。
//!
//! 描く側 (roxmltree) より甘く読むと、こちらで見落とした属性を描く側が使う。読み方の違うもの、分からないものは、読まずに断る。

use std::borrow::Cow;
use std::ops::Range;

pub(super) enum Piece<'a> {
    Open(Tag<'a>),
    /// 要素の中の文字。文字参照は戻していない。
    Text(&'a str),
    /// `<![CDATA[` の中。書かれたままの文字。
    Raw(&'a str),
    /// 注釈と処理命令。描く側では、ここで文字が分かれる。
    Break,
    Close,
}

pub(super) struct Tag<'a> {
    /// 名前空間の頭を除いた名前。
    pub name: &'a str,
    pub attributes: Vec<Attribute<'a>>,
    /// 外側にある要素の数。
    pub depth: usize,
}

pub(super) struct Attribute<'a> {
    /// 名前空間の頭を除いた名前。
    pub name: &'a str,
    /// 引用符の中。書かれたままで、文字参照は戻していない。
    pub value: &'a str,
    /// 名前の頭から、閉じる引用符まで。
    pub at: Range<usize>,
}

impl Tag<'_> {
    pub fn value(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|a| a.name == name).map(|a| a.value)
    }
}

/// どの部分も `visit` に渡す。書き方の誤りと、文字の差し替え (`<!ENTITY`) があれば `None`。
///
/// 差し替えがあると、ここで見る文字と、描く側の読む文字が違ってくる。
pub(super) fn each_piece<'a>(text: &'a str, visit: &mut dyn FnMut(Piece<'a>)) -> Option<()> {
    let mut reader = Reader { text, at: 0 };
    let mut depth = 0usize;
    while !reader.rest().is_empty() {
        if !reader.take("<") {
            visit(Piece::Text(reader.text()));
        } else if reader.take("!--") {
            reader.past("-->")?;
            visit(Piece::Break);
        } else if reader.take("![CDATA[") {
            visit(Piece::Raw(reader.past("]]>")?));
        } else if reader.take("?") {
            reader.past("?>")?;
            visit(Piece::Break);
        } else if reader.take("!DOCTYPE") {
            reader.doctype()?;
        } else if reader.take("/") {
            reader.past(">")?;
            depth = depth.checked_sub(1)?;
            visit(Piece::Close);
        } else {
            let (name, attributes, is_open) = reader.tag()?;
            visit(Piece::Open(Tag { name, attributes, depth }));
            depth += usize::from(is_open);
        }
    }
    Some(())
}

/// 文字参照を戻したもの。分からないものがあれば `None`。
pub(super) fn plain(text: &str) -> Option<Cow<'_, str>> {
    let Some((head, rest)) = text.split_once('&') else { return Some(text.into()) };
    let mut whole = head.to_owned();
    for part in rest.split('&') {
        let (name, after) = part.split_once(';')?;
        let number = |digits, radix| u32::from_str_radix(digits, radix).ok().and_then(char::from_u32);
        whole.push(match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => match name.strip_prefix('#')? {
                digits if digits.starts_with('x') => number(&digits[1..], 16)?,
                digits => number(digits, 10)?,
            },
        });
        whole.push_str(after);
    }
    Some(whole.into())
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn take(&mut self, mark: &str) -> bool {
        let is_there = self.rest().starts_with(mark);
        self.at += if is_there { mark.len() } else { 0 };
        is_there
    }

    /// `mark` の後ろまで進み、その前にあったものを返す。
    fn past(&mut self, mark: &str) -> Option<&'a str> {
        let (before, _) = self.rest().split_once(mark)?;
        self.at += before.len() + mark.len();
        Some(before)
    }

    fn text(&mut self) -> &'a str {
        let text = self.rest().split('<').next().unwrap_or_default();
        self.at += text.len();
        text
    }

    fn past_spaces(&mut self) {
        self.at += self.rest().len() - self.rest().trim_start_matches(is_space).len();
    }

    fn quoted(&mut self) -> Option<&'a str> {
        let quote = self.rest().chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let value = self.rest()[1..].split_once(quote)?.0;
        self.at += value.len() + 2;
        Some(value)
    }

    fn name(&mut self) -> Option<&'a str> {
        let is_end = |c| is_space(c) || matches!(c, '=' | '/' | '>' | '<' | '"' | '\'');
        let name = self.rest().split(is_end).next().filter(|name| !name.is_empty())?;
        self.at += name.len();
        Some(name.rsplit(':').next().unwrap_or(name))
    }

    /// 名前の頭から。中身が続くなら、最後は `true`。
    fn tag(&mut self) -> Option<(&'a str, Vec<Attribute<'a>>, bool)> {
        let name = self.name()?;
        let mut attributes = Vec::new();
        loop {
            self.past_spaces();
            if self.take(">") {
                return Some((name, attributes, true));
            }
            if self.take("/>") {
                return Some((name, attributes, false));
            }
            let start = self.at;
            let name = self.name()?;
            self.past_spaces();
            self.take("=").then_some(())?;
            self.past_spaces();
            let value = self.quoted().filter(|value| !value.contains('<'))?;
            attributes.push(Attribute { name, value, at: start..self.at });
        }
    }

    /// `<!DOCTYPE` の後ろ。外を指す `SYSTEM` は、描く側も読みに行かないので、飛ばすだけでよい。
    fn doctype(&mut self) -> Option<()> {
        loop {
            match self.rest().chars().next()? {
                '"' | '\'' => _ = self.quoted()?,
                '[' => break,
                '>' => return self.past(">").map(|_| ()),
                c => self.at += c.len_utf8(),
            }
        }
        self.at += 1;
        loop {
            self.past_spaces();
            if self.take("<!--") {
                self.past("-->")?;
            } else if self.take("<?") {
                self.past("?>")?;
            } else if ["<!ELEMENT", "<!ATTLIST", "<!NOTATION"].iter().any(|mark| self.take(mark)) {
                self.past(">")?;
            } else {
                self.take("]").then_some(())?;
                self.past_spaces();
                return self.take(">").then_some(());
            }
        }
    }
}

//! 1 つの言語の文法と、色と見出しの問い合わせ。

use std::sync::OnceLock;

use ::tree_sitter::{Language, Node, Query, QueryError};
use style::Face;
use text::Text;

use super::inner::Inner;
use super::outline;
use crate::component::Framework;
use crate::outline::Symbol;

/// 言語の表の 1 行。
#[derive(Clone, Copy)]
pub struct Entry {
    /// `editor::Language` の名前。
    pub name: &'static str,
    language: fn() -> Language,
    precedence: Precedence,
    colors: &'static [&'static str],
    outline: Outline,
    inner: &'static [Inner],
    framework: Option<Framework>,
    /// ほかの言語の中にだけ現れる。
    pub is_part: bool,
}

/// 構文木を読んで、見出しを求める。途中でやめたら `None`。
pub type Outliner = fn(Node<'_>, &Text, &dyn Fn() -> bool) -> Option<Vec<Symbol>>;

/// 見出しの求め方。
#[derive(Clone, Copy)]
enum Outline {
    None,
    Query(&'static [&'static str]),
    /// 字句だけの文法。木が平らなので、問い合わせでは中と外が分からない。
    Tokens(Outliner),
}

/// 同じ語に 2 つ以上の定義が当たるとき、どちらを使うか。文法の作者によって書き方が違う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precedence {
    First,
    Last,
}

impl Entry {
    pub const fn new(
        name: &'static str,
        language: fn() -> Language,
        precedence: Precedence,
        colors: &'static [&'static str],
    ) -> Self {
        Self {
            name,
            language,
            precedence,
            colors,
            outline: Outline::None,
            inner: &[],
            framework: None,
            is_part: false,
        }
    }

    pub const fn outline(self, outline: &'static [&'static str]) -> Self {
        Self { outline: Outline::Query(outline), ..self }
    }

    pub const fn outline_by(self, outliner: Outliner) -> Self {
        Self { outline: Outline::Tokens(outliner), ..self }
    }

    pub const fn inner(self, inner: &'static [Inner]) -> Self {
        Self { inner, ..self }
    }

    /// 単一ファイルコンポーネント。式の所を隠してから、この文法で読む。
    pub const fn framework(self, framework: Framework) -> Self {
        Self { framework: Some(framework), ..self }
    }

    pub const fn part(self) -> Self {
        Self { is_part: true, ..self }
    }

    pub const fn has_outline(&self) -> bool {
        !matches!(self.outline, Outline::None)
    }
}

pub struct Grammar {
    pub language: Language,
    pub query: Query,
    /// 問い合わせの名前ごとの色。
    pub faces: Vec<Option<Face>>,
    pub precedence: Precedence,
    /// 中の別の言語と、その所を受ける問い合わせ。
    pub inner: Vec<(&'static Inner, Query)>,
    pub framework: Option<Framework>,
    outline: Outline,
    /// 見出しを出さない人も多いので、使うときに作る。
    outline_query: OnceLock<Option<Query>>,
}

impl Grammar {
    pub fn new(entry: &Entry) -> Result<Self, QueryError> {
        let language = (entry.language)();
        let query = checked(Query::new(&language, &entry.colors.join("\n"))?);
        let faces = query.capture_names().iter().map(|name| face(name)).collect();
        let inner = entry.inner.iter().map(|i| Ok((i, Query::new(&language, i.places)?)));
        let inner = inner.collect::<Result<_, QueryError>>()?;
        let Entry { precedence, framework, outline, .. } = *entry;
        let outline_query = OnceLock::new();
        Ok(Self { language, query, faces, precedence, inner, framework, outline, outline_query })
    }

    /// 本文全体の見出し。`cancelled` が真を返したら途中でやめて `None`。
    pub fn outline(&self, root: Node<'_>, text: &Text, cancelled: &dyn Fn() -> bool) -> Option<Vec<Symbol>> {
        match self.outline {
            Outline::None => None,
            Outline::Tokens(outliner) => outliner(root, text, cancelled),
            Outline::Query(queries) => {
                let made =
                    self.outline_query.get_or_init(|| told(Query::new(&self.language, &queries.concat())));
                outline::outline(made.as_ref()?, root, text, cancelled)
            }
        }
    }
}

/// 問い合わせの書き間違い。使う人には色が付かないだけなので、試験で気付けるようにする。
pub fn told<T>(made: Result<T, QueryError>) -> Option<T> {
    debug_assert!(made.is_ok(), "{}", made.as_ref().err().map_or_else(String::new, ToString::to_string));
    made.ok()
}

/// 確かめられない条件 (`#lua-match?` など、ほかの編集器だけのもの) の付いた定義は使わない。使うと、条件に合わない所にも色が付く。
fn checked(mut query: Query) -> Query {
    for pattern in 0..query.pattern_count() {
        if query.general_predicates(pattern).iter().any(|p| p.operator.ends_with('?')) {
            query.disable_pattern(pattern);
        }
    }
    query
}

fn face(capture: &str) -> Option<Face> {
    CAPTURES.iter().find(|(name, _)| capture.starts_with(name)).map(|(_, face)| *face)
}

/// 問い合わせの名前 (先頭からの一致) と色。先にあるものを使う。
const CAPTURES: &[(&str, Face)] = &[
    ("string.special.key", Face::Property),
    ("string.special.symbol", Face::Constant),
    ("string.escape", Face::Constant),
    ("string", Face::String),
    ("character", Face::String),
    ("escape", Face::Constant),
    ("comment", Face::Comment),
    ("number", Face::Number),
    ("float", Face::Number),
    ("boolean", Face::Constant),
    ("keyword", Face::Keyword),
    ("conditional", Face::Keyword),
    ("repeat", Face::Keyword),
    ("include", Face::Keyword),
    ("exception", Face::Keyword),
    ("storageclass", Face::Keyword),
    ("preproc", Face::Keyword),
    ("type.qualifier", Face::Keyword),
    ("constructor", Face::Type),
    ("function", Face::Function),
    ("method", Face::Function),
    ("type", Face::Type),
    ("module", Face::Type),
    ("namespace", Face::Type),
    ("constant", Face::Constant),
    ("variable.builtin", Face::Constant),
    ("variable.member", Face::Property),
    ("variable", Face::Variable),
    ("parameter", Face::Variable),
    ("property", Face::Property),
    ("field", Face::Property),
    ("operator", Face::Operator),
    ("punctuation", Face::Punctuation),
    ("delimiter", Face::Punctuation),
    ("tag", Face::Tag),
    ("attribute", Face::Attribute),
    ("label", Face::Constant),
    ("markup.heading", Face::Heading),
    ("markup.strong", Face::Strong),
    ("markup.italic", Face::Emphasis),
    ("markup.strikethrough", Face::Strike),
    ("markup.raw", Face::Code),
    ("markup.link", Face::Link),
    ("markup.list", Face::ListMark),
    ("diff.plus", Face::Added),
    ("diff.minus", Face::Removed),
];

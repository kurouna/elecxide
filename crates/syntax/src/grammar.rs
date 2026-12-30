use std::sync::{LazyLock, OnceLock};

use style::Face;
use tree_sitter::{Language, Query};

use crate::outline::queries;

pub(crate) struct Grammar {
    pub language: Language,
    pub query: Query,
    /// 問い合わせの名前ごとの色。
    pub faces: Vec<Option<Face>>,
    pub precedence: Precedence,
    outline: (&'static [&'static str], OnceLock<Option<Query>>),
}

/// 同じ語に 2 つ以上の定義が当たるとき、どちらを使うか。文法の作者によって書き方が違う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Precedence {
    First,
    Last,
}

/// 問い合わせの名前 (先頭からの一致) と色。先にあるものを使う。
const CAPTURES: &[(&str, Face)] = &[
    ("string.special.key", Face::Property),
    ("string", Face::String),
    ("escape", Face::Constant),
    ("comment", Face::Comment),
    ("number", Face::Number),
    ("keyword", Face::Keyword),
    ("constructor", Face::Type),
    ("function", Face::Function),
    ("type", Face::Type),
    ("constant", Face::Constant),
    ("variable.builtin", Face::Constant),
    ("variable", Face::Variable),
    ("property", Face::Property),
    ("operator", Face::Operator),
    ("punctuation", Face::Punctuation),
    ("tag", Face::Tag),
    ("attribute", Face::Attribute),
    ("label", Face::Constant),
];

impl Grammar {
    fn new(
        language: Language,
        precedence: Precedence,
        queries: &[&str],
        outline: &'static [&'static str],
    ) -> Option<Self> {
        let query = Query::new(&language, &queries.concat()).ok()?;
        let face = |name: &&str| CAPTURES.iter().find(|(c, _)| name.starts_with(c)).map(|(_, f)| *f);
        let faces = query.capture_names().iter().map(face).collect();
        Some(Self { language, query, faces, precedence, outline: (outline, OnceLock::new()) })
    }

    /// 見出しの問い合わせ。見出しを出さない人も多いので、使うときに作る。
    pub fn outline(&self) -> Option<&Query> {
        let (queries, made) = &self.outline;
        made.get_or_init(|| Query::new(&self.language, &queries.concat()).ok()).as_ref()
    }
}

/// 元の定義は正規表現の誤記で当たらず、大文字だけの名前が型の色になる。
const RUST_CONSTANTS: &str = r#"((identifier) @constant (#match? @constant "^[A-Z][A-Z0-9_]+$"))
"#;

/// 使うときに 1 度だけ作る。
macro_rules! grammars {
    ($($name:literal => $language:expr, $precedence:ident, [$($query:expr),+], [$($outline:expr),+];)+) => {
        /// 色分けできる言語。名前は `editor::Language` のもの。
        pub const NAMES: &[&str] = &[$($name),+];

        pub(crate) fn find(name: &str) -> Option<&'static Grammar> {
            match name {
                $($name => {
                    static GRAMMAR: LazyLock<Option<Grammar>> =
                        LazyLock::new(|| Grammar::new($language.into(), Precedence::$precedence, &[$($query),+], &[$($outline),+]));
                    GRAMMAR.as_ref()
                })+
                _ => None,
            }
        }
    };
}

grammars! {
    "Rust" => tree_sitter_rust::LANGUAGE, First, [RUST_CONSTANTS, tree_sitter_rust::HIGHLIGHTS_QUERY], [queries::RUST];
    "JavaScript" => tree_sitter_javascript::LANGUAGE, Last,
        [tree_sitter_javascript::HIGHLIGHT_QUERY, tree_sitter_javascript::JSX_HIGHLIGHT_QUERY],
        [queries::JAVASCRIPT, queries::JAVASCRIPT_FIELDS];
    "TypeScript" => tree_sitter_typescript::LANGUAGE_TYPESCRIPT, Last,
        [tree_sitter_javascript::HIGHLIGHT_QUERY, tree_sitter_typescript::HIGHLIGHTS_QUERY],
        [queries::JAVASCRIPT, queries::TYPESCRIPT];
    "TSX" => tree_sitter_typescript::LANGUAGE_TSX, Last,
        [tree_sitter_javascript::HIGHLIGHT_QUERY, tree_sitter_javascript::JSX_HIGHLIGHT_QUERY,
         tree_sitter_typescript::HIGHLIGHTS_QUERY],
        [queries::JAVASCRIPT, queries::TYPESCRIPT];
    "JSON" => tree_sitter_json::LANGUAGE, First, [tree_sitter_json::HIGHLIGHTS_QUERY], [queries::JSON];
    "Python" => tree_sitter_python::LANGUAGE, Last, [tree_sitter_python::HIGHLIGHTS_QUERY], [queries::PYTHON];
}

use std::sync::LazyLock;

use editor::Face;
use tree_sitter::{Language, Query};

pub(crate) struct Grammar {
    pub language: Language,
    pub query: Query,
    /// 問い合わせの名前ごとの色。
    pub faces: Vec<Option<Face>>,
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
    fn new(language: Language, queries: &[&str]) -> Option<Self> {
        let query = Query::new(&language, &queries.concat()).ok()?;
        let face = |name: &&str| CAPTURES.iter().find(|(c, _)| name.starts_with(c)).map(|(_, f)| *f);
        let faces = query.capture_names().iter().map(face).collect();
        Some(Self { language, query, faces })
    }
}

/// 後のものを手前にすると、元の定義では大文字だけの名前が型の色になる。
const RUST_CONSTANTS: &str = r#"((identifier) @constant (#match? @constant "^[A-Z][A-Z0-9_]+$"))"#;

/// 使うときに 1 度だけ作る。
macro_rules! grammars {
    ($($name:literal => $language:expr, [$($query:expr),+];)+) => {
        /// 色分けできる言語。名前は `editor::Language` のもの。
        pub const NAMES: &[&str] = &[$($name),+];

        pub(crate) fn find(name: &str) -> Option<&'static Grammar> {
            match name {
                $($name => {
                    static GRAMMAR: LazyLock<Option<Grammar>> =
                        LazyLock::new(|| Grammar::new($language.into(), &[$($query),+]));
                    GRAMMAR.as_ref()
                })+
                _ => None,
            }
        }
    };
}

grammars! {
    "Rust" => tree_sitter_rust::LANGUAGE, [tree_sitter_rust::HIGHLIGHTS_QUERY, RUST_CONSTANTS];
    "JavaScript" => tree_sitter_javascript::LANGUAGE,
        [tree_sitter_javascript::HIGHLIGHT_QUERY, tree_sitter_javascript::JSX_HIGHLIGHT_QUERY];
    "TypeScript" => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
        [tree_sitter_javascript::HIGHLIGHT_QUERY, tree_sitter_typescript::HIGHLIGHTS_QUERY];
    "TSX" => tree_sitter_typescript::LANGUAGE_TSX,
        [tree_sitter_javascript::HIGHLIGHT_QUERY, tree_sitter_javascript::JSX_HIGHLIGHT_QUERY,
         tree_sitter_typescript::HIGHLIGHTS_QUERY];
    "JSON" => tree_sitter_json::LANGUAGE, [tree_sitter_json::HIGHLIGHTS_QUERY];
    "Python" => tree_sitter_python::LANGUAGE, [tree_sitter_python::HIGHLIGHTS_QUERY];
}

//! ファイル名から決まる言語と、そのコメントの記号。色分けの文法は `syntax` が名前で引く。

use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub struct Language {
    pub name: &'static str,
    extensions: &'static [&'static str],
    file_names: &'static [&'static str],
    pub line_comment: Option<&'static str>,
    pub block_comment: Option<(&'static str, &'static str)>,
}

const fn language(
    name: &'static str,
    extensions: &'static [&'static str],
    line_comment: Option<&'static str>,
    block_comment: Option<(&'static str, &'static str)>,
) -> Language {
    Language { name, extensions, file_names: &[], line_comment, block_comment }
}

const SLASH: Option<&str> = Some("//");
const HASH: Option<&str> = Some("#");
const C_BLOCK: Option<(&str, &str)> = Some(("/*", "*/"));
const XML_BLOCK: Option<(&str, &str)> = Some(("<!--", "-->"));

/// 先頭は、どれにも当てはまらないファイル。
static LANGUAGES: &[Language] = &[
    language("Text", &["txt"], None, None),
    language("Rust", &["rs"], SLASH, C_BLOCK),
    language("JavaScript", &["js", "mjs", "cjs", "jsx"], SLASH, C_BLOCK),
    language("TypeScript", &["ts", "mts", "cts"], SLASH, C_BLOCK),
    language("TSX", &["tsx"], SLASH, C_BLOCK),
    language("JSON", &["json", "jsonc"], SLASH, None),
    language("Python", &["py", "pyw"], HASH, None),
    language("C", &["c", "h"], SLASH, C_BLOCK),
    language("C++", &["cpp", "cc", "cxx", "hpp", "hh"], SLASH, C_BLOCK),
    language("C#", &["cs"], SLASH, C_BLOCK),
    language("Java", &["java"], SLASH, C_BLOCK),
    language("Go", &["go"], SLASH, C_BLOCK),
    language("HTML", &["html", "htm"], None, XML_BLOCK),
    language("XML", &["xml", "svg", "xaml"], None, XML_BLOCK),
    language("CSS", &["css"], None, C_BLOCK),
    language("Markdown", &["md", "markdown"], None, XML_BLOCK),
    language("TOML", &["toml"], HASH, None),
    language("YAML", &["yaml", "yml"], HASH, None),
    language("Shell", &["sh", "bash", "zsh"], HASH, None),
    language("PowerShell", &["ps1", "psm1"], HASH, Some(("<#", "#>"))),
    language("SQL", &["sql"], Some("--"), C_BLOCK),
    language("Lua", &["lua"], Some("--"), None),
    language("Ruby", &["rb"], HASH, None),
    language("Emacs Lisp", &["el"], Some(";;"), None),
    Language { file_names: &["Makefile", "makefile"], ..language("Makefile", &["mk"], HASH, None) },
    Language { file_names: &["Dockerfile"], ..language("Dockerfile", &[], HASH, None) },
];

impl Language {
    pub fn plain() -> &'static Self {
        &LANGUAGES[0]
    }

    pub fn all() -> &'static [Self] {
        LANGUAGES
    }

    pub fn of_path(path: &Path) -> &'static Self {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let extension = path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        LANGUAGES
            .iter()
            .find(|l| l.file_names.contains(&&*name) || l.extensions.contains(&&*extension))
            .unwrap_or(Self::plain())
    }
}

//! ファイル名から決まる言語と、そのコメントの記号・字下げの決め方。色分けの文法は `syntax` が名前で引く。

use std::path::Path;

use transform::Dialect;

/// 階層を何で表すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocks {
    /// 括弧。字下げは飾りなので、揃え直してよい。
    Brackets,
    /// 行末の `:` と字下げ。字下げに意味があるので、揃え直さない。
    Colons,
    /// 決まりを知らない。
    Unknown,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Language {
    pub name: &'static str,
    extensions: &'static [&'static str],
    file_names: &'static [&'static str],
    pub line_comment: Option<&'static str>,
    pub block_comment: Option<(&'static str, &'static str)>,
    pub blocks: Blocks,
    pub dialect: &'static Dialect,
}

const fn language(
    name: &'static str,
    extensions: &'static [&'static str],
    line_comment: Option<&'static str>,
    block_comment: Option<(&'static str, &'static str)>,
) -> Language {
    // `#` のコメントが無ければ、括弧の数え方は C と同じとみなす
    let hash = matches!(line_comment, Some(mark) if mark.as_bytes()[0] == b'#');
    let dialect = if hash { &Dialect::HASH } else { &Dialect::C };
    let blocks = Blocks::Unknown;
    Language { name, extensions, file_names: &[], line_comment, block_comment, blocks, dialect }
}

const SLASH: Option<&str> = Some("//");
const HASH: Option<&str> = Some("#");
const C_BLOCK: Option<(&str, &str)> = Some(("/*", "*/"));
const XML_BLOCK: Option<(&str, &str)> = Some(("<!--", "-->"));

/// 先頭は、どれにも当てはまらないファイル。
static LANGUAGES: &[Language] = &[
    language("Text", &["txt"], None, None),
    language("Rust", &["rs"], SLASH, C_BLOCK).brackets(&Dialect::RUST),
    language("JavaScript", &["js", "mjs", "cjs", "jsx"], SLASH, C_BLOCK).brackets(&Dialect::JAVASCRIPT),
    language("TypeScript", &["ts", "mts", "cts"], SLASH, C_BLOCK).brackets(&Dialect::JAVASCRIPT),
    language("TSX", &["tsx"], SLASH, C_BLOCK).brackets(&Dialect::JAVASCRIPT),
    language("JSON", &["json", "jsonc"], SLASH, None).brackets(&Dialect::JAVASCRIPT),
    language("Python", &["py", "pyw"], HASH, None).colons(),
    language("C", &["c", "h"], SLASH, C_BLOCK).brackets(&Dialect::C),
    language("C++", &["cpp", "cc", "cxx", "hpp", "hh"], SLASH, C_BLOCK).brackets(&Dialect::CPP),
    language("C#", &["cs"], SLASH, C_BLOCK).brackets(&Dialect::CSHARP),
    language("Java", &["java"], SLASH, C_BLOCK).brackets(&Dialect::C),
    language("Go", &["go"], SLASH, C_BLOCK).brackets(&Dialect::GO),
    language("Kotlin", &["kt", "kts"], SLASH, C_BLOCK).brackets(&Dialect::C),
    language("Swift", &["swift"], SLASH, C_BLOCK).brackets(&Dialect::SWIFT),
    language("Dart", &["dart"], SLASH, C_BLOCK).brackets(&Dialect::C),
    language("PHP", &["php"], SLASH, C_BLOCK).brackets(&Dialect::PHP),
    language("Protocol Buffers", &["proto"], SLASH, C_BLOCK).brackets(&Dialect::C),
    language("SCSS", &["scss"], SLASH, C_BLOCK).brackets(&Dialect::CSS),
    language("Less", &["less"], SLASH, C_BLOCK).brackets(&Dialect::CSS),
    language("HTML", &["html", "htm"], None, XML_BLOCK),
    language("XML", &["xml", "svg", "xaml"], None, XML_BLOCK),
    language("CSS", &["css"], None, C_BLOCK).brackets(&Dialect::CSS),
    language("Markdown", &["md", "markdown"], None, XML_BLOCK),
    language("TOML", &["toml"], HASH, None),
    language("YAML", &["yaml", "yml"], HASH, None).colons(),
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
    const fn brackets(self, dialect: &'static Dialect) -> Self {
        Self { blocks: Blocks::Brackets, dialect, ..self }
    }

    const fn colons(self) -> Self {
        Self { blocks: Blocks::Colons, ..self }
    }

    pub fn plain() -> &'static Self {
        &LANGUAGES[0]
    }

    pub fn all() -> &'static [Self] {
        LANGUAGES
    }

    /// 名前から。無ければ、ただの文字。
    pub(crate) fn named(name: &str) -> &'static Self {
        LANGUAGES.iter().find(|l| l.name == name).unwrap_or(Self::plain())
    }

    /// 名前か拡張子から。コードのかたまりに書く、`rust` や `rs` のような言葉。
    pub fn of_tag(tag: &str) -> Option<&'static Self> {
        let tag = tag.to_ascii_lowercase();
        let is_named = |l: &&Self| l.name.eq_ignore_ascii_case(&tag) || l.extensions.contains(&&*tag);
        LANGUAGES.iter().find(is_named)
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

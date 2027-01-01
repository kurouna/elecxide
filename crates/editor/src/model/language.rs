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
    /// このモードにするコマンドの名前。
    pub(crate) modes: &'static [&'static str],
    extensions: &'static [&'static str],
    /// 拡張子より先に決める、ファイルの名前。小文字で書く。
    file_names: &'static [&'static str],
    pub line_comment: Option<&'static str>,
    pub block_comment: Option<(&'static str, &'static str)>,
    pub blocks: Blocks,
    pub dialect: &'static Dialect,
}

const fn language(
    name: &'static str,
    modes: &'static [&'static str],
    extensions: &'static [&'static str],
    line_comment: Option<&'static str>,
    block_comment: Option<(&'static str, &'static str)>,
) -> Language {
    // `#` のコメントが無ければ、括弧の数え方は C と同じとみなす
    let hash = matches!(line_comment, Some(mark) if mark.as_bytes()[0] == b'#');
    let dialect = if hash { &Dialect::HASH } else { &Dialect::C };
    let blocks = Blocks::Unknown;
    Language { name, modes, extensions, file_names: &[], line_comment, block_comment, blocks, dialect }
}

const SLASH: Option<&str> = Some("//");
const HASH: Option<&str> = Some("#");
const DASH: Option<&str> = Some("--");
const SEMI: Option<&str> = Some(";");
const PERCENT: Option<&str> = Some("%");
const C_BLOCK: Option<(&str, &str)> = Some(("/*", "*/"));
const XML_BLOCK: Option<(&str, &str)> = Some(("<!--", "-->"));

/// 先頭は、どれにも当てはまらないファイル。
pub(crate) const LANGUAGES: &[Language] = &[
    language("Text", &["fundamental-mode", "text-mode", "plaintext-mode"], &["txt"], None, None),
    language("Rust", &["rust-mode"], &["rs"], SLASH, C_BLOCK).brackets(&Dialect::RUST),
    language("JavaScript", &["javascript-mode"], &["js", "mjs", "cjs", "jsx"], SLASH, C_BLOCK)
        .brackets(&Dialect::JAVASCRIPT),
    language("TypeScript", &["typescript-mode"], &["ts", "mts", "cts"], SLASH, C_BLOCK)
        .brackets(&Dialect::JAVASCRIPT),
    language("TSX", &["tsx-mode"], &["tsx"], SLASH, C_BLOCK).brackets(&Dialect::JAVASCRIPT),
    language(
        "JSON",
        &["json-mode"],
        &["json", "jsonc", "json5", "geojson", "webmanifest", "code-workspace"],
        SLASH,
        None,
    )
    .brackets(&Dialect::JAVASCRIPT),
    language("Python", &["python-mode"], &["py", "pyw", "pyi"], HASH, None).colons(),
    language("C", &["c-mode"], &["c", "h"], SLASH, C_BLOCK).brackets(&Dialect::C),
    language(
        "C++",
        &["cpp-mode"],
        &["cpp", "cc", "cxx", "c++", "hpp", "hh", "hxx", "h++", "inl"],
        SLASH,
        C_BLOCK,
    )
    .brackets(&Dialect::CPP),
    language("C#", &["csharp-mode"], &["cs", "csx"], SLASH, C_BLOCK).brackets(&Dialect::CSHARP),
    language("Java", &["java-mode"], &["java"], SLASH, C_BLOCK).brackets(&Dialect::JAVA),
    language("Go", &["go-mode"], &["go"], SLASH, C_BLOCK).brackets(&Dialect::GO),
    language("Kotlin", &["kotlin-mode"], &["kt", "kts"], SLASH, C_BLOCK).brackets(&Dialect::KOTLIN),
    language("Swift", &["swift-mode"], &["swift"], SLASH, C_BLOCK).brackets(&Dialect::SWIFT),
    language("Dart", &["dart-mode"], &["dart"], SLASH, C_BLOCK).brackets(&Dialect::GROOVY),
    language("PHP", &["php-mode"], &["php", "phtml"], SLASH, C_BLOCK).brackets(&Dialect::PHP),
    language("Protocol Buffers", &["protobuf-mode", "proto-mode"], &["proto"], SLASH, C_BLOCK)
        .brackets(&Dialect::C),
    language("SCSS", &["scss-mode"], &["scss"], SLASH, C_BLOCK).brackets(&Dialect::CSS),
    language("Less", &["less-mode", "less-css-mode"], &["less"], SLASH, C_BLOCK).brackets(&Dialect::CSS),
    language("HTML", &["html-mode"], &["html", "htm", "xhtml"], None, XML_BLOCK).scripted(),
    language("Vue", &["vue-mode"], &["vue"], None, XML_BLOCK).scripted(),
    language("Svelte", &["svelte-mode"], &["svelte"], None, XML_BLOCK).scripted(),
    language(
        "XML",
        &["xml-mode", "svg-mode"],
        &[
            "xml", "svg", "xaml", "xsd", "xsl", "xslt", "plist", "resx", "csproj", "vbproj", "fsproj",
            "props", "targets",
        ],
        None,
        XML_BLOCK,
    ),
    language("CSS", &["css-mode"], &["css"], None, C_BLOCK).brackets(&Dialect::CSS),
    language("Markdown", &["markdown-mode"], &["md", "markdown", "mdown", "mkd"], None, XML_BLOCK),
    language("TOML", &["toml-mode"], &["toml"], HASH, None),
    language("YAML", &["yaml-mode"], &["yaml", "yml"], HASH, None).hashes_at_words().colons(),
    language("Shell", &["bash-mode", "sh-mode"], &["sh", "bash", "zsh", "ksh"], HASH, None).hashes_at_words(),
    language("PowerShell", &["powershell-mode"], &["ps1", "psm1", "psd1"], HASH, Some(("<#", "#>")))
        .hashes_in_perl(),
    language("SQL", &["sql-mode"], &["sql", "ddl"], DASH, C_BLOCK),
    language("Lua", &["lua-mode"], &["lua"], DASH, None),
    language("Ruby", &["ruby-mode"], &["rb", "rake", "gemspec"], HASH, None),
    language("Emacs Lisp", &["emacs-lisp-mode", "elisp-mode"], &["el"], Some(";;"), None),
    language("Makefile", &["makefile-mode"], &["mk", "mak"], HASH, None).named(&["makefile", "gnumakefile"]),
    language("Dockerfile", &["dockerfile-mode"], &["dockerfile"], HASH, None)
        .hashes_at_words()
        .named(&["dockerfile", "containerfile"]),
    // 色分けの文法がある言語は、`syntax` が決める。無ければ、コメントの操作だけが効く
    language("AsciiDoc", &["adoc-mode", "asciidoc-mode"], &["adoc", "asciidoc"], SLASH, None),
    language("Apache", &["apache-mode"], &[], HASH, None).named(&[".htaccess"]),
    language("Batch", &["bat-mode", "batch-mode", "cmd-mode"], &["bat", "cmd"], Some("REM"), None),
    language("Clojure", &["clojure-mode"], &["clj", "cljs", "cljc", "edn"], SEMI, None),
    language("CMake", &["cmake-mode"], &["cmake"], HASH, None).named(&["cmakelists.txt"]),
    language("CoffeeScript", &["coffee-mode", "coffeescript-mode"], &["coffee", "cson", "iced"], HASH, None),
    language("Conf", &["conf-mode"], &["conf"], HASH, None).hashes_at_words().named(&[
        ".env",
        ".gitignore",
        ".gitattributes",
    ]),
    language("Crystal", &["crystal-mode"], &["cr"], HASH, None),
    language("Diff", &["diff-mode", "patch-mode"], &["diff", "patch"], None, None),
    language("Elixir", &["elixir-mode"], &["ex", "exs"], HASH, None),
    language("Erlang", &["erlang-mode"], &["erl", "hrl"], PERCENT, None),
    language("F#", &["fsharp-mode"], &["fs", "fsx", "fsi"], SLASH, Some(("(*", "*)"))),
    language(
        "GLSL",
        &["glsl-mode"],
        &["glsl", "vert", "frag", "comp", "geom", "tesc", "tese"],
        SLASH,
        C_BLOCK,
    )
    .brackets(&Dialect::C),
    language("GraphQL", &["graphql-mode"], &["graphql", "gql"], HASH, None),
    language("Groovy", &["groovy-mode", "gradle-mode"], &["groovy", "gradle"], SLASH, C_BLOCK)
        .brackets(&Dialect::GROOVY),
    language("Haskell", &["haskell-mode"], &["hs", "lhs"], DASH, Some(("{-", "-}"))),
    language("INI", &["ini-mode"], &["ini", "cfg"], SEMI, None).named(&[".editorconfig"]),
    language("Julia", &["julia-mode"], &["jl"], HASH, None),
    language("LaTeX", &["latex-mode", "tex-mode"], &["tex", "ltx", "sty", "cls"], PERCENT, None),
    language("Lisp", &["lisp-mode"], &["lisp", "cl", "lsp"], Some(";;"), None),
    language("Nginx", &["nginx-mode"], &[], HASH, None).hashes_at_words().named(&["nginx.conf"]),
    language("Nim", &["nim-mode"], &["nim", "nims"], HASH, None),
    language("Nix", &["nix-mode"], &["nix"], HASH, C_BLOCK),
    language("Objective-C", &["objc-mode", "objective-c-mode"], &["m", "mm"], SLASH, C_BLOCK)
        .brackets(&Dialect::C),
    language("OCaml", &["ocaml-mode", "tuareg-mode"], &["ml", "mli"], None, Some(("(*", "*)"))),
    language("Perl", &["perl-mode"], &["pl", "pm"], HASH, None).hashes_in_perl(),
    language("Properties", &["properties-mode"], &["properties"], HASH, None),
    language("R", &["r-mode"], &["r"], HASH, None),
    language("Sass", &["sass-mode"], &["sass"], SLASH, None),
    language("Scala", &["scala-mode"], &["scala", "sc"], SLASH, C_BLOCK).brackets(&Dialect::KOTLIN),
    language("Verilog", &["verilog-mode"], &["v", "sv", "svh"], SLASH, C_BLOCK),
    language("VHDL", &["vhdl-mode"], &["vhdl", "vhd"], DASH, None),
    language("Vim", &["vim-mode", "vimrc-mode"], &["vim"], Some("\""), None).named(&[".vimrc", ".gvimrc"]),
];

impl Language {
    const fn brackets(self, dialect: &'static Dialect) -> Self {
        Self { blocks: Blocks::Brackets, dialect, ..self }
    }

    /// 括弧で段が決まるのは、中のスクリプトだけ。
    const fn scripted(self) -> Self {
        Self { dialect: &Dialect::JAVASCRIPT, ..self }
    }

    /// `#` は、語の初めにあるときだけコメント。
    const fn hashes_at_words(self) -> Self {
        Self { dialect: &Dialect::SHELL, ..self }
    }

    /// `#` は、`$#` と `${#` のほかはコメント。
    const fn hashes_in_perl(self) -> Self {
        Self { dialect: &Dialect::PERL, ..self }
    }

    const fn colons(self) -> Self {
        Self { blocks: Blocks::Colons, ..self }
    }

    const fn named(self, file_names: &'static [&'static str]) -> Self {
        Self { file_names, ..self }
    }

    pub fn plain() -> &'static Self {
        &LANGUAGES[0]
    }

    pub fn all() -> &'static [Self] {
        LANGUAGES
    }

    /// 名前から。無ければ、ただの文字。
    pub(crate) fn of_name(name: &str) -> &'static Self {
        LANGUAGES.iter().find(|l| l.name == name).unwrap_or(Self::plain())
    }

    /// 名前か拡張子から。コードのかたまりに書く、`rust` や `rs` のような言葉。
    pub fn of_tag(tag: &str) -> Option<&'static Self> {
        let tag = tag.to_ascii_lowercase();
        let is_named = |l: &&Self| l.name.eq_ignore_ascii_case(&tag) || l.extensions.contains(&&*tag);
        LANGUAGES.iter().find(is_named)
    }

    pub fn of_path(path: &Path) -> &'static Self {
        Self::known(path).unwrap_or(Self::plain())
    }

    /// 名前から分かる言葉。知らない名前なら `None`。
    pub fn known(path: &Path) -> Option<&'static Self> {
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        let extension = path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        let by_name = LANGUAGES.iter().find(|l| l.file_names.contains(&&*name));
        by_name.or_else(|| LANGUAGES.iter().find(|l| l.extensions.contains(&&*extension)))
    }
}

//! 言語の表。足すときは、ここに 1 行と、`tests/samples` に見本を足す。

use std::sync::{LazyLock, OnceLock};

use super::grammar::{
    Entry, Grammar,
    Precedence::{First, Last},
    told,
};
use super::inner::Inner;
use super::outline::{code, css, data, swift};
use crate::component::Framework;

const ASCIIDOC_INLINE: &str = "AsciiDoc inline";
const MARKDOWN_INLINE: &str = "Markdown inline";
const FLAT: &str = include_str!("colors/flat.scm");
const FLAT_NAMES: &str = include_str!("colors/flat_names.scm");
const HTML: &[&str] = &[tree_sitter_html::HIGHLIGHTS_QUERY, include_str!("colors/html.scm")];

/// 名前は `editor::Language` のもの。
static ENTRIES: &[Entry] = &[
    Entry::new(
        "Rust",
        || tree_sitter_rust::LANGUAGE.into(),
        First,
        &[include_str!("colors/rust.scm"), tree_sitter_rust::HIGHLIGHTS_QUERY],
    )
    .outline(&[code::RUST]),
    Entry::new(
        "JavaScript",
        || tree_sitter_javascript::LANGUAGE.into(),
        Last,
        &[tree_sitter_javascript::HIGHLIGHT_QUERY, tree_sitter_javascript::JSX_HIGHLIGHT_QUERY],
    )
    .outline(&[code::JAVASCRIPT, code::JAVASCRIPT_ONLY]),
    Entry::new(
        "TypeScript",
        || tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        Last,
        &[tree_sitter_javascript::HIGHLIGHT_QUERY, tree_sitter_typescript::HIGHLIGHTS_QUERY],
    )
    .outline(&[code::JAVASCRIPT, code::TYPESCRIPT]),
    Entry::new(
        "TSX",
        || tree_sitter_typescript::LANGUAGE_TSX.into(),
        Last,
        &[
            tree_sitter_javascript::HIGHLIGHT_QUERY,
            tree_sitter_javascript::JSX_HIGHLIGHT_QUERY,
            tree_sitter_typescript::HIGHLIGHTS_QUERY,
        ],
    )
    .outline(&[code::JAVASCRIPT, code::TYPESCRIPT]),
    Entry::new("JSON", || tree_sitter_json::LANGUAGE.into(), First, &[tree_sitter_json::HIGHLIGHTS_QUERY])
        .outline(&[data::JSON]),
    Entry::new(
        "Python",
        || tree_sitter_python::LANGUAGE.into(),
        Last,
        &[tree_sitter_python::HIGHLIGHTS_QUERY],
    )
    .outline(&[code::PYTHON]),
    Entry::new("C", || tree_sitter_c::LANGUAGE.into(), Last, &[tree_sitter_c::HIGHLIGHT_QUERY])
        .outline(&[code::C]),
    Entry::new(
        "C++",
        || tree_sitter_cpp::LANGUAGE.into(),
        Last,
        &[tree_sitter_c::HIGHLIGHT_QUERY, tree_sitter_cpp::HIGHLIGHT_QUERY, include_str!("colors/cpp.scm")],
    )
    .outline(&[code::C, code::CPP]),
    Entry::new("C#", || tree_sitter_c_sharp::LANGUAGE.into(), Last, &[tree_sitter_c_sharp::HIGHLIGHTS_QUERY])
        .outline(&[code::CSHARP]),
    Entry::new("Java", || tree_sitter_java::LANGUAGE.into(), Last, &[tree_sitter_java::HIGHLIGHTS_QUERY])
        .outline(&[code::JAVA]),
    Entry::new("Go", || tree_sitter_go::LANGUAGE.into(), First, &[tree_sitter_go::HIGHLIGHTS_QUERY])
        .outline(&[code::GO]),
    Entry::new(
        "Kotlin",
        || tree_sitter_kotlin_ng::LANGUAGE.into(),
        Last,
        &[include_str!("colors/kotlin.scm")],
    )
    .outline(&[code::KOTLIN]),
    Entry::new("Dart", || tree_sitter_dart::LANGUAGE.into(), Last, &[tree_sitter_dart::HIGHLIGHTS_QUERY])
        .outline(&[code::DART]),
    Entry::new(
        "PHP",
        || tree_sitter_php::LANGUAGE_PHP.into(),
        Last,
        &[tree_sitter_php::HIGHLIGHTS_QUERY, include_str!("colors/php.scm")],
    )
    .outline(&[code::PHP]),
    Entry::new(
        "Protocol Buffers",
        || tree_sitter_proto::LANGUAGE.into(),
        Last,
        &[tree_sitter_proto::HIGHLIGHTS_QUERY],
    )
    .outline(&[code::PROTO]),
    Entry::new("HTML", || tree_sitter_html::LANGUAGE.into(), Last, HTML).outline(&[data::HTML]).inner(&[
        Inner { language: "JavaScript", places: "(script_element (raw_text) @place)" },
        Inner { language: "CSS", places: "(style_element (raw_text) @place)" },
    ]),
    Entry::new("Vue", || tree_sitter_html::LANGUAGE.into(), Last, HTML).framework(Framework::Vue),
    Entry::new("Svelte", || tree_sitter_html::LANGUAGE.into(), Last, HTML).framework(Framework::Svelte),
    Entry::new("XML", || tree_sitter_xml::LANGUAGE_XML.into(), Last, &[tree_sitter_xml::XML_HIGHLIGHT_QUERY]),
    Entry::new("CSS", || tree_sitter_css::LANGUAGE.into(), Last, &[tree_sitter_css::HIGHLIGHTS_QUERY])
        .outline_by(css::css),
    Entry::new(
        "SCSS",
        || tree_sitter_css::LANGUAGE.into(),
        Last,
        &[tree_sitter_css::HIGHLIGHTS_QUERY, include_str!("colors/scss.scm")],
    )
    .outline_by(css::scss),
    Entry::new(
        "Less",
        || tree_sitter_css::LANGUAGE.into(),
        Last,
        &[tree_sitter_css::HIGHLIGHTS_QUERY, include_str!("colors/scss.scm")],
    )
    .outline_by(css::scss),
    Entry::new("Sass", || grammars::SASS.into(), Last, &[FLAT, include_str!("colors/sass.scm")])
        .outline_by(css::sass),
    Entry::new("Markdown", || tree_sitter_md::LANGUAGE.into(), Last, &[include_str!("colors/markdown.scm")])
        .inner(&[Inner { language: MARKDOWN_INLINE, places: "[(inline) (pipe_table_cell)] @place" }]),
    Entry::new(
        MARKDOWN_INLINE,
        || tree_sitter_md::INLINE_LANGUAGE.into(),
        Last,
        &[include_str!("colors/markdown_inline.scm")],
    )
    .part(),
    Entry::new(
        "TOML",
        || tree_sitter_toml_ng::LANGUAGE.into(),
        Last,
        &[tree_sitter_toml_ng::HIGHLIGHTS_QUERY],
    )
    .outline(&[data::TOML]),
    Entry::new("YAML", || tree_sitter_yaml::LANGUAGE.into(), Last, &[tree_sitter_yaml::HIGHLIGHTS_QUERY])
        .outline(&[data::YAML]),
    Entry::new("Shell", || tree_sitter_bash::LANGUAGE.into(), Last, &[tree_sitter_bash::HIGHLIGHT_QUERY])
        .outline(&[code::SHELL]),
    Entry::new(
        "PowerShell",
        || tree_sitter_powershell::LANGUAGE.into(),
        Last,
        &[tree_sitter_powershell::HIGHLIGHTS_QUERY, include_str!("colors/powershell.scm")],
    )
    .outline(&[code::POWERSHELL]),
    Entry::new(
        "SQL",
        || tree_sitter_sequel::LANGUAGE.into(),
        Last,
        &[tree_sitter_sequel::HIGHLIGHTS_QUERY, include_str!("colors/sql.scm")],
    )
    .outline(&[code::SQL]),
    Entry::new("Lua", || tree_sitter_lua::LANGUAGE.into(), Last, &[tree_sitter_lua::HIGHLIGHTS_QUERY])
        .outline(&[code::LUA]),
    Entry::new(
        "Ruby",
        || tree_sitter_ruby::LANGUAGE.into(),
        Last,
        &[tree_sitter_ruby::HIGHLIGHTS_QUERY, include_str!("colors/ruby.scm")],
    )
    .outline(&[code::RUBY]),
    Entry::new(
        "Emacs Lisp",
        || tree_sitter_elisp::LANGUAGE.into(),
        Last,
        &[tree_sitter_elisp::HIGHLIGHTS_QUERY, include_str!("colors/elisp.scm")],
    )
    .outline(&[code::EMACS_LISP]),
    Entry::new("Makefile", || tree_sitter_make::LANGUAGE.into(), Last, &[tree_sitter_make::HIGHLIGHTS_QUERY])
        .outline(&[data::MAKEFILE]),
    Entry::new(
        "Dockerfile",
        || tree_sitter_containerfile::LANGUAGE.into(),
        Last,
        &[tree_sitter_containerfile::HIGHLIGHTS_QUERY],
    )
    .outline(&[data::DOCKERFILE]),
    Entry::new("Batch", || tree_sitter_batch::LANGUAGE.into(), Last, &[tree_sitter_batch::HIGHLIGHTS_QUERY])
        .outline(&[data::BATCH]),
    Entry::new("CMake", || tree_sitter_cmake::LANGUAGE.into(), Last, &[tree_sitter_cmake::HIGHLIGHTS_QUERY])
        .outline(&[code::CMAKE]),
    Entry::new("Diff", || tree_sitter_diff::LANGUAGE.into(), Last, &[include_str!("colors/diff.scm")])
        .outline(&[data::DIFF]),
    Entry::new(
        "GLSL",
        || tree_sitter_glsl::LANGUAGE_GLSL.into(),
        Last,
        &[tree_sitter_glsl::HIGHLIGHTS_QUERY, tree_sitter_c::HIGHLIGHT_QUERY],
    )
    .outline(&[code::C]),
    Entry::new(
        "GraphQL",
        || tree_sitter_graphql::LANGUAGE.into(),
        Last,
        &[include_str!("colors/graphql.scm")],
    )
    .outline(&[code::GRAPHQL]),
    Entry::new(
        "Haskell",
        || tree_sitter_haskell::LANGUAGE.into(),
        First,
        &[include_str!("colors/haskell.scm"), tree_sitter_haskell::HIGHLIGHTS_QUERY],
    )
    .outline(&[code::HASKELL]),
    Entry::new("Julia", || tree_sitter_julia::LANGUAGE.into(), Last, &[include_str!("colors/julia.scm")])
        .outline(&[code::JULIA]),
    Entry::new(
        "Lisp",
        || tree_sitter_commonlisp::LANGUAGE_COMMONLISP.into(),
        Last,
        &[include_str!("colors/lisp.scm")],
    )
    .outline(&[code::LISP]),
    Entry::new("Nginx", || tree_sitter_nginx::LANGUAGE.into(), Last, &[include_str!("colors/nginx.scm")]),
    Entry::new("Nix", || tree_sitter_nix::LANGUAGE.into(), First, &[tree_sitter_nix::HIGHLIGHTS_QUERY]),
    Entry::new(
        "Objective-C",
        || tree_sitter_objc::LANGUAGE.into(),
        Last,
        &[tree_sitter_c::HIGHLIGHT_QUERY, tree_sitter_objc::HIGHLIGHTS_QUERY],
    )
    .outline(&[code::C, code::OBJECTIVE_C]),
    Entry::new(
        "Properties",
        || tree_sitter_properties::LANGUAGE.into(),
        Last,
        &[tree_sitter_properties::HIGHLIGHTS_QUERY],
    ),
    Entry::new("R", || tree_sitter_r::LANGUAGE.into(), Last, &[tree_sitter_r::HIGHLIGHTS_QUERY])
        .outline(&[code::R]),
    Entry::new("Scala", || tree_sitter_scala::LANGUAGE.into(), Last, &[tree_sitter_scala::HIGHLIGHTS_QUERY])
        .outline(&[code::SCALA]),
    Entry::new("VHDL", || tree_sitter_vhdl::LANGUAGE.into(), Last, &[tree_sitter_vhdl::HIGHLIGHTS_QUERY])
        .outline(&[code::VHDL]),
    Entry::new(
        "Perl",
        || ts_parser_perl::LANGUAGE.into(),
        Last,
        &[ts_parser_perl::HIGHLIGHTS_QUERY, include_str!("colors/perl.scm")],
    )
    .outline(&[code::PERL]),
    Entry::new(
        "Groovy",
        || dekobon_tree_sitter_groovy::LANGUAGE.into(),
        Last,
        &[dekobon_tree_sitter_groovy::HIGHLIGHTS_QUERY],
    )
    .outline(&[code::GROOVY]),
    Entry::new(
        "Vim",
        || arborium_vim::language().into(),
        Last,
        &[arborium_vim::HIGHLIGHTS_QUERY, include_str!("colors/vim.scm")],
    )
    .outline(&[code::VIM]),
    Entry::new(
        "Elixir",
        || tree_sitter_elixir::LANGUAGE.into(),
        Last,
        &[tree_sitter_elixir::HIGHLIGHTS_QUERY],
    )
    .outline(&[code::ELIXIR]),
    Entry::new(
        "Erlang",
        || tree_sitter_erlang::LANGUAGE.into(),
        Last,
        &[tree_sitter_erlang::HIGHLIGHTS_QUERY],
    )
    .outline(&[code::ERLANG]),
    Entry::new(
        "Clojure",
        || tree_sitter_clojure_orchard::LANGUAGE.into(),
        Last,
        &[include_str!("colors/clojure.scm"), tree_sitter_clojure_orchard::HIGHLIGHTS_QUERY],
    )
    .outline(&[code::CLOJURE]),
    Entry::new(
        "INI",
        || tree_sitter_ini::LANGUAGE.into(),
        Last,
        &[tree_sitter_ini::HIGHLIGHTS_QUERY, include_str!("colors/ini.scm")],
    )
    .outline(&[data::INI]),
    // 書き方の決まりは無いが、`名前 = 値` と `#` の注釈が多い
    Entry::new(
        "Conf",
        || tree_sitter_ini::LANGUAGE.into(),
        Last,
        &[tree_sitter_ini::HIGHLIGHTS_QUERY, include_str!("colors/ini.scm")],
    )
    .outline(&[data::INI]),
    Entry::new(
        "LaTeX",
        || codebook_tree_sitter_latex::LANGUAGE.into(),
        Last,
        &[include_str!("colors/latex.scm")],
    )
    .outline(&[data::LATEX]),
    Entry::new("AsciiDoc", tree_sitter_asciidoc::language, Last, &[include_str!("colors/asciidoc.scm")])
        .outline(&[data::ASCIIDOC])
        .inner(&[Inner { language: ASCIIDOC_INLINE, places: "[(line) (table_cell_content)] @place" }]),
    Entry::new(
        ASCIIDOC_INLINE,
        tree_sitter_asciidoc_inline::language,
        Last,
        &[include_str!("colors/asciidoc_inline.scm")],
    )
    .part(),
    // ここから、字句だけの自作の文法
    Entry::new(
        "Swift",
        || grammars::SWIFT.into(),
        Last,
        &[FLAT, FLAT_NAMES, include_str!("colors/swift.scm")],
    )
    .outline_by(swift::outline),
    Entry::new(
        "Verilog",
        || grammars::VERILOG.into(),
        Last,
        &[FLAT, FLAT_NAMES, include_str!("colors/verilog.scm")],
    ),
    Entry::new(
        "F#",
        || grammars::FSHARP.into(),
        Last,
        &[FLAT, FLAT_NAMES, include_str!("colors/fsharp.scm")],
    ),
    Entry::new(
        "OCaml",
        || grammars::OCAML.into(),
        Last,
        &[FLAT, FLAT_NAMES, include_str!("colors/ocaml.scm")],
    ),
    Entry::new(
        "Crystal",
        || grammars::CRYSTAL.into(),
        Last,
        &[FLAT, FLAT_NAMES, include_str!("colors/crystal.scm")],
    ),
    Entry::new("Nim", || grammars::NIM.into(), Last, &[FLAT, FLAT_NAMES, include_str!("colors/nim.scm")]),
    Entry::new(
        "CoffeeScript",
        || grammars::COFFEESCRIPT.into(),
        Last,
        &[FLAT, FLAT_NAMES, include_str!("colors/coffeescript.scm")],
    ),
    Entry::new("Apache", || grammars::APACHE.into(), Last, &[FLAT, include_str!("colors/apache.scm")]),
];

/// 作るのに時間のかかるものがあるので、使う言語だけを、1 度だけ作る。
static MADE: LazyLock<Vec<OnceLock<Option<Grammar>>>> =
    LazyLock::new(|| ENTRIES.iter().map(|_| OnceLock::new()).collect());

pub fn find(name: &str) -> Option<&'static Grammar> {
    let at = ENTRIES.iter().position(|entry| entry.name == name)?;
    MADE[at].get_or_init(|| told(Grammar::new(&ENTRIES[at]))).as_ref()
}

/// 色分けできる言語。
pub fn languages() -> impl Iterator<Item = &'static str> {
    ENTRIES.iter().filter(|entry| !entry.is_part).map(|entry| entry.name)
}

pub fn has_colors(language: &str) -> bool {
    languages().any(|name| name == language)
}

/// 見出しを木から求められる言語か。
pub fn has_outline(language: &str) -> bool {
    ENTRIES.iter().any(|entry| entry.name == language && entry.has_outline())
}

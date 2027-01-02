//! 元: elecxzy `src/utils/outline/*.test.ts`

use std::time::Duration;

use proptest::prelude::*;
use syntax::{Document, Symbol};

pub fn outline(language: &str, source: &str) -> Vec<Symbol> {
    let text = source.into();
    if let Some(found) = syntax::outline_of_lines(language, &text, &|| false) {
        return found;
    }
    let mut d = Document::new(language).expect("language");
    assert!(d.update(text, None, &|| false));
    d.outline(&|| false).unwrap_or_else(|| panic!("{language} has no outline"))
}

/// 深さの分だけ字下げした、種類と名前。
pub fn shown(language: &str, source: &str) -> Vec<String> {
    let line = |s: &Symbol| format!("{}{} {}", "  ".repeat(s.depth), s.kind, s.name);
    outline(language, source).iter().map(line).collect()
}

#[test]
fn nothing_is_listed_in_an_empty_text() {
    for name in syntax::languages().filter(|name| syntax::has_outline(name)) {
        assert_eq!(outline(name, ""), [], "{name}");
    }
    assert!(!syntax::has_outline("Text"));
}

/// 元: elecxzy `src/utils/outline/htmlOutlineParser.test.ts`
#[test]
fn html_headings() {
    let of = |source| shown("HTML", source);
    assert_eq!(of("<h1>Title</h1>\n<h2>Sub</h2>"), ["h1 Title", "  h2 Sub"]);
    assert_eq!(of("<h1>A <b>bold</b> C</h1><title>Doc</title>"), ["h1 A bold C", "h1 Doc"]);
    assert_eq!(of("<h1></h1>"), ["h1 (Empty h1)"]);
    assert_eq!(of("<H2>x</H2><h7>no</h7><p>a</p>"), ["h2 x"]);
    assert_eq!(of("<h2><h3>deep</h3></h2>"), ["h2 deep"], "中の見出しは、外の名前になる");
    assert_eq!(of("<h2><div><h3>a</h3></div><h4>b</h4></h2><h5>c</h5>"), ["h2 ab", "  h5 c"]);
    assert_eq!(
        of("<h1>open\n<h2>a</h2>\n<p>b</p>\n<h3>c</h3>"),
        ["h2 a", "  h3 c"],
        "閉じ忘れは、後ろを隠さない"
    );
    let hidden =
        "<!-- <h1>old</h1> --><script>\"<h2>x</h2>\"</script><style>/*<h3>y</h3>*/</style><h2>real</h2>";
    assert_eq!(of(hidden), ["h2 real"]);
}

/// 元: elecxzy `src/utils/outline/braceOutlineParser.languages.test.ts`
#[test]
fn css_rules() {
    let source = ":root {\n --main: #333;\n}\nbody, h1 {\n margin: 0;\n}\n@media (max-width: 600px) {\n .card {\n top: 0;\n }\n}\n\
                  @keyframes spin {\n from { top: 0 }\n}";
    let expected = [
        "rule :root",
        "rule body, h1",
        "rule @media (max-width: 600px)",
        "  rule .card",
        "rule @keyframes spin",
    ];
    assert_eq!(shown("CSS", source), expected);
}

/// `/*/` は、まだ閉じていない。
#[test]
fn a_comment_does_not_end_where_it_begins() {
    for language in ["CSS", "SCSS", "Less"] {
        assert_eq!(shown(language, "/*/ .x {} */ .a {}"), ["rule .a"], "{language}");
    }
    assert_eq!(shown("Sass", ".a /*/ .x */\n  b: c"), ["rule .a"]);
}

/// 日本語の入力のまま打った全角の空白や、改行しない空白があっても、落ちない。
#[test]
fn wide_spaces_after_a_name_are_read() {
    for space in ["\u{3000}", "\u{a0}", "\u{2003}", "\u{feff}", "é", "。"] {
        for language in ["CSS", "SCSS", "Less"] {
            let found = shown(language, &format!(".a{space} {{ b: url{space}(c) }} .d {{}}"));
            assert!(
                found.len() == 2 && found[0].starts_with("rule .a") && found[1] == "rule .d",
                "{found:?}"
            );
        }
        let found = shown("Sass", &format!(".a{space}.b\n  c: d{space}\n.e\n  f: g"));
        assert!(found.len() == 2 && found[0].starts_with("rule .a") && found[1] == "rule .e", "{found:?}");
    }
}

/// `url(` と読むのは、名前の初めから `url` のときだけ。中の `{` は、そのときだけ構文ではない。
#[test]
fn only_a_whole_word_is_an_address() {
    for language in ["CSS", "SCSS", "Less"] {
        for address in ["url(a{b)", "URL(a{b)", "url(  a{b )"] {
            assert_eq!(
                shown(language, &format!("a {{ b: {address} }} c {{}}")),
                ["rule a", "rule c"],
                "{address}"
            );
        }
        // `curl(a(b))` の `(` は、どれも数える。1 つ余ると、次の規則が引数の中になる
        for call in ["curl(a(b))", "my_url(a(b))", "my-url(a(b))", "é-url(a(b))", "url2(a(b))"] {
            let source = format!("{call}\n.c {{ d: e }}");
            assert_eq!(shown(language, &source).len(), 1, "{language} {call}");
        }
        assert_eq!(shown(language, r".a\( { b: c } .d { e: f }"), [r"rule .a\(", "rule .d"], "{language}");
    }
    assert_eq!(shown("Sass", "$a: curl(b(\n  c))\n.d\n  e: f"), ["rule .d"]);
}

/// 場合ごとに分けて書いた関数は 1 つに見せる。引数の数が違っても、続いていれば同じもの。
#[test]
fn clauses_of_one_function_are_one_heading() {
    // 中に別の関数があっても、外側の隣を見失わない
    let nested = "defmodule A do\n defmacro m(1) do\n  quote do\n   def x(1), do: 1\n   def x(2), do: 2\n  end\n end\n \
                  defmacro m(2), do: 2\nend";
    assert_eq!(shown("Elixir", nested), ["mod A", "  macro m", "    fn x"]);
    let source =
        "defmodule A do\n  def f(0), do: 1\n  def f(n), do: n\n  def g, do: 2\n  def f(a, b), do: a\nend\n";
    assert_eq!(shown("Elixir", source), ["mod A", "  fn f", "  fn g", "  fn f"]);
    let source = "f(0) -> 1;\nf(N) -> N.\ng() -> 2.\n";
    assert_eq!(shown("Erlang", source), ["fn f", "fn g"]);
    let first = outline("Erlang", source)[0].range.clone();
    assert_eq!(&source[first], "f(0) -> 1;\nf(N) -> N.", "中身は、終わりの場合まで");
    // 分けて書く言語でなければ、同じ名前でも別のもの
    assert_eq!(shown("Perl", "sub f { 1 }\nsub f { 2 }\n"), ["fn f", "fn f"]);
}

#[test]
fn latex_sections() {
    let of = |source| shown("LaTeX", source);
    let source = "\\chapter{A}\n\\section{B $x$ \\emph{c}}\n\\subsection*{D}\n\\subsubsection{E}\n\\section[short]{F}\n\\chapter{G}\n";
    let expected = [
        "chapter A",
        "  section B $x$ \\emph{c}",
        "    section D",
        "      section E",
        "  section F",
        "chapter G",
    ];
    assert_eq!(of(source), expected);
    assert_eq!(of("\\section{}\n\\section{開いた"), ["section "], "閉じるまでは数えない");
}

#[test]
fn asciidoc_titles() {
    let source = "= A\n\n== B\n\n==== C\n\n----\n== code\n----\n\n// == no\n\n=== D\n\n== E\n";
    assert_eq!(shown("AsciiDoc", source), ["h1 A", "  h2 B", "    h4 C", "    h3 D", "  h2 E"]);
}

#[test]
fn rust() {
    let source = "mod a {\n struct S;\n impl S { fn f() {} }\n impl<T> From<T> for S { fn g() {} }\n}\n\
                  trait T { fn h(); }\nconst N: u8 = 1;\nfn main() { const M: u8 = 1; }\nmacro_rules! m { () => {} }\nmod b;";
    let expected = [
        "mod a",
        "  struct S",
        "  impl S",
        "    fn f",
        "  impl From<T> for S",
        "    fn g",
        "trait T",
        "  fn h",
        "const N",
        "fn main",
        "macro m",
    ];
    assert_eq!(shown("Rust", source), expected);
}

#[test]
fn typescript() {
    let source = "class A { m() {} f = () => 1; x = 1 }\ninterface I { a: 1 }\ntype T = 1;\nenum E { A }\n\
                  const g = async () => { function inner() {} };\nexport default function h() {}\nnamespace N { class B {} }";
    let expected = [
        "class A",
        "  fn m",
        "  fn f",
        "interface I",
        "type T",
        "enum E",
        "fn g",
        "  fn inner",
        "fn h",
        "mod N",
        "  class B",
    ];
    assert_eq!(shown("TypeScript", source), expected);
    assert_eq!(shown("TSX", source), expected);
    assert_eq!(shown("JavaScript", "class A { m() {} f = () => 1 }"), ["class A", "  fn m", "  fn f"]);
}

#[test]
fn python_and_json() {
    let source = "class A:\n    def f(self): pass\n\n@d\nasync def g(): pass\n";
    assert_eq!(shown("Python", source), ["class A", "  fn f", "fn g"]);
    let source = r#"{ "a": 1, "b": { "c": 2, "d": [ { "e": {} } ] } }"#;
    assert_eq!(shown("JSON", source), ["key a", "key b", "  key d", "    key e"]);
}

#[test]
fn markdown_headings() {
    let of = |source| shown("Markdown", source);
    assert_eq!(of("# A\ntext\n### B\n## C ##\n# D C#\n"), ["h1 A", "  h3 B", "  h2 C", "h1 D C#"]);
    assert_eq!(of("#no\n####### seven\n#\n    # code\n#  名前  "), ["h1 名前"]);
    assert_eq!(of("```ts\n# no\n```ts\n# no\n```  \n# yes\n~~~\n# no\n```\n"), ["h1 yes"]);
    assert_eq!(of("A\n===\n\nB\n---\n"), ["h1 A", "  h2 B"]);
    assert_eq!(of("| a |\n---\n- x\n---\n\n---\n1. y\n---\n"), Vec::<String>::new());
    assert_eq!(of("---\ntitle: x\n# note\ntags:\n  - a\n---\n# A"), ["h1 A"]);
    assert_eq!(of("---\ntext\n---\n"), ["h2 text"], "項目が無ければ、ただの水平線");
}

#[test]
fn where_things_are() {
    let source = "// x\nfn main() {}\n";
    let found = outline("Rust", source);
    assert_eq!(&source[found[0].range.clone()], "fn main() {}");
}

#[test]
fn a_cancelled_outline_gives_nothing() {
    // 自分で字句を読む言語は、それぞれの所で確かめている
    for (language, line) in [
        ("Rust", "fn a() {}\n"),
        ("Swift", "func a() {}\n"),
        ("CSS", "a {}\n"),
        ("SCSS", "a {}\n"),
        ("Sass", "a\n b: c\n"),
    ] {
        let source = line.repeat(50_000);
        let mut d = Document::new(language).expect("language");
        assert!(d.update(source.as_str().into(), None, &|| false));
        // 読み始めてから取り消しても、終わりまで読まない
        let asked = std::cell::Cell::new(0);
        let stop = || asked.replace(asked.get() + 1) > 0;
        assert_eq!(d.outline(&stop), None, "{language}");
        assert!(asked.get() < 10, "{language}: {}", asked.get());
    }
    let source = "# a\n".repeat(50_000);
    assert_eq!(syntax::outline_of_lines("Markdown", &source.as_str().into(), &|| true), None);
}

/// 閉じ忘れや入れ子がどれだけ続いても、長さに見合った時間で終わる。2 乗なら何秒も掛かる。
#[test]
fn broken_text_takes_time_in_proportion() {
    let (many, deep) = (20_000, 4_000);
    for (language, open, close, count) in [
        ("CSS", "(", ";)", many),
        ("SCSS", "(", ";)", many),
        ("Less", "(", ";)", many),
        ("CSS", "@media{", "", many),
        ("SCSS", "@if{", "}", many),
        ("SCSS", "a{", "}", many),
        ("Sass", "(", ")", many),
        ("Swift", "var ", "", many),
        ("Swift", "(", "}", many),
        ("Swift", "{(", "}", many),
        ("Swift", "class A ", "", many),
        ("HTML", "<h1>", "</h1>", deep),
        ("HTML", "<h1>", "", deep),
    ] {
        let source = open.repeat(count) + &close.repeat(count);
        let mut d = Document::new(language).expect("language");
        assert!(d.update(source.as_str().into(), None, &|| false));
        let (found, took) = stopwatch::time(|| d.outline(&|| false));
        assert!(found.is_some() && took < Duration::from_secs(1), "{language} {open:?} {close:?}: {took:?}");
    }
    // かっこの中の宣言は、引数の名前かもしれないので、先まで読む
    let source = format!("({}", "class ".repeat(many));
    let mut d = Document::new("Swift").expect("language");
    assert!(d.update(source.as_str().into(), None, &|| false));
    stopwatch::within(Duration::from_secs(1), || d.outline(&|| false));
}

/// 深い字下げの中で、かっこの続きの行がどれだけあっても、外側の規則の数を掛けた時間にはならない。
#[test]
fn deep_sass_takes_time_in_proportion() {
    let deep: String = (0..2_000).map(|n| format!("{}.a\n", " ".repeat(n))).collect();
    let source = deep + &" ".repeat(2_000) + "$a: (\n" + &"1,\n".repeat(100_000) + ")\n";
    let mut d = Document::new("Sass").expect("language");
    assert!(d.update(source.as_str().into(), None, &|| false));
    let found = stopwatch::within(Duration::from_secs(2), || d.outline(&|| false)).expect("outline");
    assert!(found.len() == 2_000 && found.iter().all(|s| s.range.end == source.trim_end().len()));
}

/// 改行も `;` も無い長い 1 行でも、途中でやめられる。
#[test]
fn one_long_line_can_be_cancelled() {
    for (language, piece) in
        [("CSS", "a "), ("CSS", "(;)"), ("SCSS", "(;)"), ("Less", "a "), ("Sass", "a "), ("Swift", "a ")]
    {
        let mut d = Document::new(language).expect("language");
        assert!(d.update(piece.repeat(50_000).as_str().into(), None, &|| false));
        let asked = std::cell::Cell::new(0);
        let stop = || asked.replace(asked.get() + 1) > 0;
        assert_eq!(d.outline(&stop), None, "{language} {piece:?}");
        assert!(asked.get() < 10, "{language} {piece:?}: {}", asked.get());
    }
}

proptest! {
    /// 何が書いてあっても、落ちずに、本文の中の範囲を返す。
    #[test]
    fn any_text_can_be_outlined(pieces in prop::collection::vec(prop_oneof![
        prop::sample::select(vec![
            "{", "}", "(", ")", "[", "]", ";", "=", "\"", "'", "`", "\\", "\n", "\n  ", "/*", "*/", "//", "#{", "@{", "url(", "curl(", ".a", "@if ",
            "class A", "func f", "var x", "def a", "<h1>", "</h1>", "a: ", ",", "\u{3000}", "\u{a0}", "あ", "😀",
        ]).prop_map(str::to_owned),
        "\\PC{0,3}",
    ], 0..30)) {
        let source = pieces.concat();
        for name in ["CSS", "SCSS", "Less", "Sass", "Swift", "HTML", "Markdown", "Elixir", "TypeScript"] {
            for s in outline(name, &source) {
                prop_assert!(source.get(s.range.clone()).is_some(), "{} {:?}", name, s);
            }
        }
    }

    #[test]
    fn headings_are_in_order_and_inside_each_other(lines in prop::collection::vec("(#{0,7} ?[a#]{0,3}|=+|-+|```|~~~|a: b|)", 0..40)) {
        let source = lines.join("\n");
        let found = outline("Markdown", &source);
        for s in &found {
            prop_assert!(source.is_char_boundary(s.range.start) && s.range.end <= source.len());
        }
        prop_assert!(found.windows(2).all(|p| p[0].range.start < p[1].range.start && p[1].depth <= p[0].depth + 1));
    }
}

//! 元: elecxzy `src/utils/outline/*.test.ts`

use proptest::prelude::*;
use syntax::{Document, Symbol};

fn outline(language: &str, source: &str) -> Vec<Symbol> {
    let text = source.into();
    if let Some(found) = syntax::outline_of_lines(language, &text, &|| false) {
        return found;
    }
    let mut d = Document::new(language).expect("language");
    assert!(d.update(text, None, &|| false));
    d.outline(&|| false).unwrap_or_else(|| panic!("{language} has no outline"))
}

/// 深さの分だけ字下げした、種類と名前。
fn shown(language: &str, source: &str) -> Vec<String> {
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
    let source = "fn a() {}\n".repeat(50_000);
    let mut d = Document::new("Rust").expect("language");
    assert!(d.update(source.as_str().into(), None, &|| false));
    assert_eq!(d.outline(&|| true), None);
    assert_eq!(syntax::outline_of_lines("Markdown", &source.as_str().into(), &|| true), None);
}

proptest! {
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

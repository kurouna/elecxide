//! 元: elecxzy `src/utils/outline/braceOutlineParser.languages.test.ts` の表。elecxide だけの行を後ろに足した。
//!
//! 表は `declarations.txt` にある。`=== 言語: 何を確かめるか` の後に本文、`---` の後に見出しの木。見出しの無いことを確かめるなら、`---` で終える。

use proptest::prelude::*;

use super::outline::{outline, shown};

const CASES: &str = include_str!("declarations.txt");

/// 言語と題と本文と、見出しの木。
fn cases() -> impl Iterator<Item = (&'static str, &'static str, &'static str, Vec<&'static str>)> {
    CASES.strip_prefix("=== ").expect("first case").split("\n=== ").map(|case| {
        let (head, rest) = case.split_once('\n').expect("head");
        let (language, title) = head.split_once(": ").expect("language");
        let (source, wanted) = rest.split_once("\n---").expect("outline");
        (language, title, source, wanted.lines().skip(1).collect())
    })
}

#[test]
fn declarations_of_each_language() {
    let mut wrong = Vec::new();
    for (language, title, source, wanted) in cases() {
        // 終わりに改行があっても同じ
        for source in [source.to_owned(), format!("{source}\n")] {
            let found = shown(language, &source);
            if found != wanted {
                wrong.push(format!("{language}: {title}\n{}", found.join("\n")));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// 見出しは、中身の終わりの括弧まで。
#[test]
fn a_heading_covers_its_body() {
    let of = |language, source: &str| -> Vec<String> {
        outline(language, source).iter().map(|s| source[s.range.clone()].to_owned()).collect()
    };
    let source = "struct A {\n func f(_ g: () -> Void = { }) { \"}\" }\n}\nlet x = 1\n";
    let f = "func f(_ g: () -> Void = { }) { \"}\" }";
    assert_eq!(of("Swift", source), [&format!("struct A {{\n {f}\n}}"), f]);
    assert_eq!(of("Swift", "class A {\n func f() {"), ["class A {\n func f() {", "func f() {"]);
    assert_eq!(of("SCSS", "/* x */ .a { // }\n}\n.b {"), [".a { // }\n}", ".b {"]);
}

const MARKS: &[&str] =
    &["{", "{", "}", "}", "(", ")", "[", "]", ";", ":", "=", "\"", "'", "\\", "é", "\n", "\n", " "];
const SWIFT: &[&str] = &[
    "class A ",
    "class A {",
    "func f",
    "func f() {",
    "var x: Int {",
    "var class ",
    "init",
    "init() {",
    "actor ",
    "for ",
    "extension A.B ",
    "\\(",
    "/a{/",
    "#/",
    "/#",
    "`a`",
    "\"\"\"",
];
const CSS: &[&str] = &[
    ".b",
    ".a {",
    "a:hover {",
    "#{",
    "@{",
    "url(",
    "/*",
    "*/",
    "//",
    "@if $a {",
    "&-x ",
    "@media (",
    "b: c ",
];

fn half_written() -> impl Strategy<Value = (&'static str, String)> {
    let of = |languages: &'static [&'static str], words: &[&'static str]| {
        let words: Vec<_> = MARKS.iter().chain(words).chain(words).copied().collect();
        (prop::sample::select(languages), prop::collection::vec(prop::sample::select(words), 0..40))
    };
    prop_oneof![of(&["Swift"], SWIFT), of(&["CSS", "SCSS", "Less"], CSS)]
        .prop_map(|(language, words)| (language, words.concat()))
}

proptest! {
    /// 自分で括弧を数える言語では、どんな書きかけでも、見出しは本文の中にあり、親は子を包む。
    #[test]
    fn half_written_text_has_sound_headings((language, source) in half_written()) {
        let found = outline(language, &source);
        let mut parents: Vec<&syntax::Symbol> = Vec::new();
        for symbol in &found {
            prop_assert!(source.get(symbol.range.clone()).is_some_and(|s| !s.is_empty()), "{symbol:?}");
            prop_assert!(!symbol.name.is_empty());
            parents.truncate(symbol.depth);
            prop_assert_eq!(parents.len(), symbol.depth);
            for parent in &parents {
                prop_assert!(parent.range.start <= symbol.range.start && symbol.range.end <= parent.range.end);
            }
            parents.push(symbol);
        }
    }
}

//! 字下げで書く Sass。決まりは Sass の仕様 (sass-lang.com の Syntax と Comments) による。

use std::time::Duration;

use proptest::prelude::*;
use style::Face;

use super::flat::words_of;
use super::outline::{outline, shown};

fn words(source: &str, wanted: Face) -> Vec<&str> {
    words_of("Sass", source, wanted)
}

/// 注釈は、始まりより深く字下げした行が続く間、続く。空の行をはさんでもよい。
#[test]
fn a_comment_goes_on_while_lines_are_deeper() {
    for (source, comment) in [
        ("// a\n   b\n\n   c: 1\nd: 2", "// a\n   b\n\n   c: 1"),
        ("/* a\n   b\n   c: 1\nd: 2", "/* a\n   b\n   c: 1"),
        ("  // a\n  d: 2", "// a"),
        ("  // a\n d: 2", "// a"),
        ("\t// a\n\t\tb: 1\n\td: 2", "// a\n\t\tb: 1"),
        ("// a\n\n\nd: 2", "// a"),
        ("// a\n  b: 1 // c\nd: 2", "// a\n  b: 1 // c"),
        ("/* a */ d: 2", "/* a */"),
        ("/* a\n  b */ d: 2", "/* a\n  b */ d: 2"),
        ("x: y // a\n  d: 2", "// a"),
        ("x: y /* a\n  d: 2", "/* a"),
        ("x: y /* a */ + 2", "/* a */"),
        ("日本 'x' // a\n                 d: 2", "// a"),
        ("// a\r\n   b: 1\r\nd: 2", "// a\r\n   b: 1\r"),
    ] {
        assert_eq!(words(source, Face::Comment), [comment], "{source:?}");
        let numbers: &[&str] = if comment.contains("*/ d") { &[] } else { &["2"] };
        assert_eq!(words(source, Face::Number), numbers, "{source:?}");
    }
}

/// `//` は、番地と文字列の中では注釈ではない。
#[test]
fn slashes_of_an_address_are_not_a_comment() {
    for source in ["a: url(http://b.c/d.png) 1", "a: \"//\" 1", "a: 'x//y' 1", "@import url(//b.c/d) 1"] {
        assert_eq!(words(source, Face::Comment), Vec::<&str>::new(), "{source}");
        assert_eq!(words(source, Face::Number), ["1"], "{source}");
    }
    assert_eq!(words("a: url(#{$b}/c.png) 1", Face::Variable), ["$b"]);
}

/// 同じ語でも、セレクターの行と、そうでない行で、意味が違う。
#[test]
fn words_are_read_by_the_kind_of_their_line() {
    let source =
        "a.b #top > li:hover, ul::before\n  color: red\n  background-color: #fff\n  &-x &.y\n    margin: 0\n";
    assert_eq!(words(source, Face::Tag), ["a", "li", "ul", "&", "-x", "&"]);
    assert_eq!(words(source, Face::Property), ["b", "#top", "color", "background-color", "y", "margin"]);
    assert_eq!(words(source, Face::Attribute), [":hover", "::before"]);
    assert_eq!(words(source, Face::String), ["#fff"]);
    assert_eq!(words("+ .b\n~ p\n> a\n* i\n", Face::Tag), ["p", "a", "i"]);
    assert_eq!(words("@media screen and (min-width: 10px)\n", Face::Property), ["min-width"]);
    assert_eq!(words("  --gap: 1\n  -webkit-box: 2\n", Face::Property), ["--gap", "-webkit-box"]);
}

#[test]
fn mixins_and_functions_have_their_color() {
    let source = "=a($x)\n+b(1)\n@mixin c\n@include d(2)\n@function e($y)\n  @return f($y)\n.g\n  +h\n  width: calc(1px)";
    assert_eq!(words(source, Face::Function), ["a", "b", "c", "d", "e", "f", "h", "calc"]);
    assert_eq!(words(source, Face::Keyword), ["@mixin", "@include", "@function", "@return"]);
    let source =
        "@use 'a' as b\n$x: 1 !default\n@if not $x\n  @extend %c\n@each $i in 1, 2\n@else if $x == null";
    let keywords = ["@use", "as", "!default", "@if", "not", "@extend", "@each", "in", "@else", "if"];
    assert_eq!(words(source, Face::Keyword), keywords);
    assert_eq!(words(source, Face::Constant), ["null"]);
}

#[test]
fn an_expression_in_a_name_is_code() {
    assert_eq!(words(".a-#{$b}-c\n  #{$p}-top: #{$q + 1}px", Face::Variable), ["$b", "$p", "$q"]);
    assert_eq!(words("a: \"x #{$b + \"c\"} y\" 1", Face::Variable), ["$b"]);
}

/// 中身のあるセレクターと定義が並ぶ。制御の文と値のまとまりと、動きの段は並べない。
#[test]
fn rules_are_listed_by_indentation() {
    let of = |source: &str| shown("Sass", source);
    assert_eq!(
        of("=box($r)\n  a: b\n@mixin c\n  a: b\n@function d($x)\n  @return $x\n%e\n  a: b\n"),
        ["rule =box($r)", "rule @mixin c", "rule @function d($x)", "rule %e"]
    );
    assert_eq!(
        of(".a\n  .b\n    c: d\n  .e\n    f: g\n.h\n  i: j"),
        ["rule .a", "  rule .b", "  rule .e", "rule .h"]
    );
    assert_eq!(
        of(".a\n  @if $x\n    .b\n      c: d\n  @else\n    .e\n      f: g"),
        ["rule .a", "  rule .b", "  rule .e"]
    );
    for control in
        ["@each $i in 1, 2", "@for $i from 1 through 3", "@while $i > 0", "@include m", "+m", "+m($x)"]
    {
        assert_eq!(of(&format!("{control}\n  .b\n    c: d")), ["rule .b"], "{control}");
    }
    for selector in
        ["+ .b", "+.b", "~ p", "> a", "&:hover", "&-x", "a:not(.b)", "@media (a: b)", "#{$a}", "[a=\"b:\"]"]
    {
        assert_eq!(of(&format!("{selector}\n  c: d")), [format!("rule {selector}")], "{selector}");
    }
    assert_eq!(
        of("@keyframes a\n  from\n    b: c\n  50%\n    b: c\n.d\n  e: f"),
        ["rule @keyframes a", "rule .d"]
    );
    assert_eq!(of(".a\n  font:\n    size: 1px\n  margin: auto\n    top: 0\n"), ["rule .a"]);
    assert_eq!(of("$a: (b: c,\n  d: e)\n.f\n  g: h"), ["rule .f"]);
}

/// `,` で終わるセレクターは次の行に続く。注釈は、名前にも中身にもならない。
#[test]
fn names_may_take_lines_and_leave_out_comments() {
    let of = |source: &str| shown("Sass", source);
    assert_eq!(of(".a,\n.b\n  c: d"), ["rule .a, .b"]);
    assert_eq!(of(".a, // x\n.b /* y */ i // z\n  c: d"), ["rule .a, .b i"]);
    assert_eq!(of(".a\n  // .b\n    .c\n      d: e\n  f: g"), ["rule .a"]);
    assert_eq!(of("// .a\n  .b\n    c: d\n.e\n\n  // x\n\n  f: g"), ["rule .e"]);
    assert_eq!(of(".a\n// x\n.b\n  c: d"), ["rule .b"], "中身は注釈だけ");
    assert_eq!(of(".a\r\n\t.b\r\n\t\tc: d\r\n"), ["rule .a", "  rule .b"]);
    assert_eq!(of("a[b=\"//\"]\n  c: url(//d)\n  e\n    f: g"), ["rule a[b=\"//\"]", "  rule e"]);
}

/// 文が終われない所では、行を分けられる。初めの 2 つは、Sass の仕様 (Syntax の Multiline statements) の例。
#[test]
fn statements_may_take_lines() {
    let of = |source: &str| shown("Sass", source);
    assert_eq!(
        of(".grid\n  display: grid\n  grid-template: (\n    \"header\" min-content\n    \"main\" 1fr\n  )\n"),
        ["rule .grid"]
    );
    let each = "@for\n  $i from\n  1 through 3\n    ul:nth-child(3n + #{$i})\n      margin-left: $i * 10\n";
    assert_eq!(of(each), ["rule ul:nth-child(3n + #{$i})"]);
    assert_eq!(
        of("@mixin foo(\n  $a,\n  $b: 1\n)\n  color: red\n.c\n  d: e"),
        ["rule @mixin foo( $a, $b: 1 )", "rule .c"]
    );
    assert_eq!(
        of("@function f(\n$a: (b: \")\"), // )\n$c)\n  @return $a"),
        ["rule @function f( $a: (b: \")\"), $c)"]
    );
    assert_eq!(of("@include foo(\n  $a\n)\n  .c\n    d: e"), ["rule .c"]);
    assert_eq!(
        of("@media screen and\n  (min-width: 1px)\n  .c\n    d: e"),
        ["rule @media screen and (min-width: 1px)", "  rule .c"]
    );
    assert_eq!(
        of("@keyframes a\n  from\n    b: c\n.d\n  e: f"),
        ["rule @keyframes a", "rule .d"],
        "動きの段は終われる"
    );
    // かっこの中に何があっても、釣り合う所までが 1 つの文
    for inside in [
        "$a: url(a.png),\n  $b: 1",
        "$a: url(\"a.png\"),\n  $b: 1",
        "$a, /* 1) x */\n  $b: 1",
        "$a, // (\n  $b: 1",
        "$a: \")\",\n  $b: [1,\n 2]",
        "$a: #{f(\")\")},\n  $b: 1",
    ] {
        let found = of(&format!("@mixin m(\n  {inside}\n)\n  color: red\n.c\n  d: e"));
        assert_eq!(found.len(), 2, "{inside}: {found:?}");
        assert!(found[0].starts_with("rule @mixin m( $a") && found[1] == "rule .c", "{inside}: {found:?}");
    }
    let many: String = (0..100).map(|i| format!("  $argument-number-{i}: 1px,\n")).collect();
    assert!(of(&format!("@mixin m(\n{many}  $z\n)\n  a: b"))[0].starts_with("rule @mixin m("));
    assert_eq!(of("@if f(\n  $a\n) and f(\n  $b\n)\n  .c\n    d: e"), ["rule .c"]);
    for cut in ["@if $a ==\n  $b", "@if $a and\n  $b", "@if $x\n  a: b\n@else if\n  $a"] {
        assert_eq!(of(&format!("{cut}\n    .c\n      d: e")), ["rule .c"], "{cut}");
    }
    // 中身を持たない文は、続きの行があっても規則ではない
    for plain in ["$a: 1 +\n  2", "$a: [\n  1,\n  2\n]", "@use \"a\" with\n  ($b: 1)", "@return $a +\n  1"] {
        assert_eq!(of(&format!("{plain}\n.c\n  d: e")), ["rule .c"], "{plain}");
    }
    // 書きかけの `,` とかっこは、後ろの規則を飲まない
    assert_eq!(of(".a\n  b: c,\n.d\n  e: f"), ["rule .a", "rule .d"]);
    assert_eq!(of(".a\n  b: calc(1px\n.c\n  d: e(1)\n"), ["rule .a", "rule .c"]);
    let far = format!("$a: (\n{})\n.c\n  d: e", "  key: value,\n".repeat(200));
    assert_eq!(of(&far), ["rule .c"]);
}

/// 1 行が長くても、続きの行が多くても、長さに見合った時間で終わる。2 乗なら何秒も掛かる。
#[test]
fn long_lines_and_long_lists_take_time_in_proportion() {
    for (piece, end) in [("a /* x */ ", ""), ("  k: \"v\",\n", ".c\n  d: e\n"), ("  f(\n", "")] {
        let source = piece.repeat(20_000) + end;
        stopwatch::within(Duration::from_secs(1), || outline("Sass", &source));
    }
}

#[test]
fn a_rule_reaches_its_last_line() {
    let source = ".a\n  .b\n    c: d,\n      e\n\n  f: g // h\n\n.i\n  j: k\n";
    let found: Vec<_> = outline("Sass", source).iter().map(|s| &source[s.range.clone()]).collect();
    assert_eq!(
        found,
        [".a\n  .b\n    c: d,\n      e\n\n  f: g // h", ".b\n    c: d,\n      e", ".i\n  j: k"]
    );
}

/// 宣言ではない行。`@` は、その行の字下げになる。
const NOISE: &[&str] = &[
    "color: red",
    "",
    "// .ghost\n@  .ghost\n@    a: b",
    "/* .ghost\n@  .ghost",
    "+m(1)",
    "@include m\n@  b: c",
    "font:\n@  size: 1px",
    "content: \".ghost\"",
    "transition: a,\n@  b",
    "$m: (a: b,\n@  c: d)",
];

#[derive(Clone, Debug)]
struct Rule {
    noise: usize,
    inner: Vec<Rule>,
}

fn rules() -> impl Strategy<Value = Vec<Rule>> {
    let leaf = (0..NOISE.len()).prop_map(|noise| Rule { noise, inner: Vec::new() });
    let rule = leaf.prop_recursive(4, 30, 4, |rule| {
        (0..NOISE.len(), prop::collection::vec(rule, 0..4)).prop_map(|(noise, inner)| Rule { noise, inner })
    });
    prop::collection::vec(rule, 1..5)
}

fn write(rules: &[Rule], depth: usize, step: &str, source: &mut String, wanted: &mut Vec<String>) {
    let indent = step.repeat(depth);
    for rule in rules {
        let name = format!(".r{}", wanted.len());
        wanted.push(format!("{}rule {name}", "  ".repeat(depth)));
        let inner = format!("{indent}{step}");
        *source += &format!("{indent}{name}\n{inner}a: b\n");
        write(&rule.inner, depth + 1, step, source, wanted);
        *source += &format!("{inner}{}\n", NOISE[rule.noise].replace("\n@", &format!("\n{inner}")));
    }
}

proptest! {
    /// 木を本文にして読むと、元の木に戻る。
    #[test]
    fn a_tree_written_by_indentation_is_read_back(rules in rules(), step in prop::sample::select(vec!["  ", " ", "\t", "    "])) {
        let (mut source, mut wanted) = (String::new(), Vec::new());
        write(&rules, 0, step, &mut source, &mut wanted);
        prop_assert_eq!(shown("Sass", &source), wanted, "{}", source);
    }

    /// どんな書きかけでも、見出しは本文の中にあり、次の行の初めより手前で終わる。
    #[test]
    fn half_written_text_has_sound_rules(words in prop::collection::vec(word(), 0..40)) {
        let source = words.concat();
        let found = outline("Sass", &source);
        for symbol in &found {
            let covered = source.get(symbol.range.clone());
            prop_assert!(covered.is_some_and(|s| !s.is_empty() && s == s.trim()), "{symbol:?}");
            prop_assert!(!symbol.name.is_empty());
        }
        for pair in found.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            prop_assert!(a.range.start < b.range.start && b.depth <= a.depth + 1);
            prop_assert_eq!(b.depth > a.depth, b.range.end <= a.range.end);
        }
    }
}

fn word() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec![
        "\n",
        "\n  ",
        "\n    ",
        "\n\t",
        "\r\n",
        " ",
        ".a",
        "b: c",
        ",",
        "&:hover",
        "//",
        "/*",
        "*/",
        "\"",
        "'",
        "#{",
        "}",
        "url(",
        ")",
        "(",
        "\\",
        "日本",
        "@if",
        "+m",
        "=m",
        "@keyframes x",
        "from",
        "50%",
    ])
}

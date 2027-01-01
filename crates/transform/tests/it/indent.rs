//! 元: elecxzy `utils/indentRules.*.test.ts`、`utils/electricIndent.test.ts`。
//! 例は `fixtures/indent.json` に入力と答えの組で持つ (elecxzy のテストから取り出したもの)。

use std::ops::Range;
use std::time::Duration;

use constants::editing::INDENT_LOOK_BACK_MAX_BYTES;
use proptest::prelude::*;
use serde_json::Value;
use stopwatch::time;
use text::Text;
use transform::{Dialect, deindent, newline_indent, reindent, shift};

use crate::apply;

const TAB: usize = 4;

/// elecxzy のモードの名前から。知らないモードは JavaScript と同じに読む。
fn dialect(mode: &Value) -> &'static Dialect {
    match mode.as_str().unwrap_or_default().to_lowercase().as_str() {
        "rust" => &Dialect::RUST,
        "csharp" => &Dialect::CSHARP,
        "swift" => &Dialect::SWIFT,
        "cpp" => &Dialect::CPP,
        "php" => &Dialect::PHP,
        "go" => &Dialect::GO,
        "css" | "scss" | "less" => &Dialect::CSS,
        "c" | "java" | "kotlin" | "dart" | "protobuf" => &Dialect::C,
        "python" | "yaml" => &Dialect::HASH,
        _ => &Dialect::JAVASCRIPT,
    }
}

fn number(value: &Value) -> usize {
    usize::try_from(value.as_u64().expect("a number")).expect("small")
}

fn lines(value: &Value) -> Vec<&str> {
    value.as_array().expect("lines").iter().map(|l| l.as_str().expect("a line")).collect()
}

fn run(source: &[&str], range: Range<usize>, dialect: &'static Dialect, tab: usize) -> Vec<String> {
    let source = source.join("\n");
    let edits = reindent(&Text::from(source.as_str()), range, dialect, tab);
    apply(&source, &edits).split('\n').map(str::to_owned).collect()
}

fn js(source: &str) -> String {
    let source: Vec<_> = source.split('\n').collect();
    run(&source, 0..source.len(), &Dialect::JAVASCRIPT, TAB).join("\n")
}

#[test]
fn the_cases_of_elecxzy() {
    let cases: Value = serde_json::from_str(include_str!("../fixtures/indent.json")).expect("valid");
    let rows = |name: &str| cases[name].as_array().expect("rows").clone();
    let mut wrong = Vec::new();
    for case in rows("reindent") {
        let source = lines(&case[2]);
        let got = run(&source, 0..source.len(), dialect(&case[0]), number(&case[1]));
        if got != lines(&case[3]) {
            wrong.push(format!("{case}\n   got {got:?}"));
        }
    }
    for case in rows("after") {
        let tab = number(&case[1]);
        let got = run(&[case[2].as_str().expect("a line"), "x"], 1..2, dialect(&case[0]), tab);
        let columns = text::display_width(got[1].trim_end_matches('x'), tab);
        if columns != number(&case[3]) {
            wrong.push(format!("{case}\n   got {columns}"));
        }
    }
    for case in rows("newline") {
        let [before, after, inner, closing] = [2, 3, 4, 5].map(|i| case[i].as_str().expect("a string"));
        let colon = matches!(case[0].as_str(), Some("python" | "yaml" | "Python" | "YAML"));
        let got = newline_indent(before, after, dialect(&case[0]), colon, number(&case[1]));
        if (&*got.inner, &*got.closing) != (inner, closing) {
            wrong.push(format!("{case}\n   got {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn text_that_spans_lines_is_left_alone() {
    assert_eq!(js("{\nlet a = `\n  x {\n\n`;\nb\n}"), "{\n    let a = `\n  x {\n\n`;\n    b\n}");
    assert_eq!(js("{\n/*\n * a (\n   */\nb\n}"), "{\n    /*\n * a (\n   */\n    b\n}");
    // 途中から始めても、そこが文字列の中だと分かる
    let source = ["let a = `", "  x", "  `;", "  b"];
    assert_eq!(run(&source, 1..4, &Dialect::JAVASCRIPT, TAB), ["let a = `", "  x", "  `;", "b"]);
}

/// 文字列やコメントの終わりの行の空白は、中身なので、段の基準にしない。
#[test]
fn the_end_of_a_comment_is_not_a_level() {
    for (source, from) in [
        (vec!["{", "    /*", "     * a", "     */", "b"], 4),
        (vec!["{", "    let a = `", "x`;", "b"], 3),
        (vec!["{", "    f(`", "x`, {", "        b"], 3),
        (vec!["{", "    /* a", "", "  b */", "", "c"], 5),
    ] {
        let whole = run(&source, 0..source.len(), &Dialect::JAVASCRIPT, TAB);
        assert_eq!(run(&source, from..source.len(), &Dialect::JAVASCRIPT, TAB), whole, "{source:?}");
    }
}

#[test]
fn tabs_are_kept_where_they_are_used() {
    assert_eq!(js("a {\n\tb\nc {\nd"), "a {\n\tb\n\tc {\n\t\td");
}

#[test]
fn shifting_by_columns() {
    let run = |source: &str, columns| {
        let text = Text::from(source);
        apply(source, &shift(&text, 0..text.line_count(), columns, TAB))
    };
    assert_eq!(run("a\n  b\n\n\tc", 1), " a\n   b\n\n\t c");
    assert_eq!(run("a\n  b\n    c", -3), "a\nb\n c");
    assert_eq!(run("\ta\n\t\tb", -4), "a\n\tb");
}

/// 幅の無いタブでは桁を作れないので、空白で作る。
#[test]
fn a_tab_without_width_is_not_used() {
    let text = Text::from("\ta {\nb\n}");
    assert_eq!(shift(&text, 0..1, 2, 0), [(0..1, "   ".to_owned())]);
    assert_eq!(reindent(&text, 0..3, &Dialect::JAVASCRIPT, 0), [(0..1, String::new())]);
    assert_eq!(newline_indent("\ta {", "}", &Dialect::JAVASCRIPT, false, 0).inner, " ");
}

#[test]
fn removing_the_indentation_of_what_was_cut() {
    assert_eq!(deindent("a\n    b\n      c\n  d", 4, TAB), "a\nb\n  c\nd");
    assert_eq!(deindent("\ta\n\u{3000}\u{3000}b", 2, TAB), "  a\n\u{3000}b");
    assert_eq!(deindent("  a", 0, TAB), "  a");
}

#[test]
fn a_huge_line_only_passes_its_indentation_on() {
    let before = "  ".to_owned() + &"{".repeat(100_000);
    assert_eq!(newline_indent(&before, "", &Dialect::C, false, TAB).inner, "  ");
}

/// 桁区切りを文字列の始まりと読むと、その行の残りの括弧を数え落とす。
#[test]
fn separated_digits_are_not_characters() {
    let indented = |source: &str, dialect| {
        let source: Vec<_> = source.split('\n').collect();
        run(&source, 0..source.len(), dialect, TAB).join("\n")
    };
    for number in
        ["1'000", "1'000'0", "0xFF'ff", "3.14'15", ".5'0", "0b1'0u", "'1'", "'a'", "u8'1'", "L'('", "x1'('"]
    {
        for dialect in [&Dialect::C, &Dialect::CPP] {
            let source = format!("f({number});\ng({number}, [] {{\na\n}});\nb");
            let expected = format!("f({number});\ng({number}, [] {{\n    a\n}});\nb");
            assert_eq!(indented(&source, dialect), expected);
        }
    }
    assert_eq!(indented("echo 1'(' {\na\n}", &Dialect::HASH), "echo 1'(' {\n    a\n}", "シェルでは文字列");
}

/// Tab を押すたびに、巨大なファイルの先頭から読まない。
#[test]
fn only_what_is_near_is_read_before_a_line() {
    let source = |far: usize| format!("/*\n{}{{\na", ("x".repeat(79) + "\n").repeat(far / 80 + 1));
    let indented = |source: &str| {
        let text = Text::from(source);
        let last = text.line_count() - 1;
        let edits = reindent(&text, last..last + 1, &Dialect::C, TAB);
        apply(source, &edits).lines().last().map(str::to_owned)
    };
    assert_eq!(indented(&source(1000)).as_deref(), Some("a"), "コメントの中");
    assert_eq!(indented(&source(INDENT_LOOK_BACK_MAX_BYTES)).as_deref(), Some("    a"));
    // 直前の行が巨大なら、字下げを写すだけ
    let huge = format!("  {}\na", "{".repeat(100_000));
    assert_eq!(indented(&huge).as_deref(), Some("  a"));
}

/// 開く行・間の行・閉じる行と、中身を何段深くするか。
const BLOCKS: &[(&[&str], usize)] = &[
    (&["if (a) {", "}"], 1),
    (&["if (a) {", "} else {", "}"], 1),
    (&["try {", "} catch (e) {", "} finally {", "}"], 1),
    (&["xs.forEach((x) => {", "});"], 1),
    (&["const a = [{", "}];"], 1),
    (&["const f = xs.map((x) => ({", "}));"], 1),
    (&["useEffect(() => {", "}, [dep]);"], 1),
    (&["foo(", ");"], 1),
    (&["foo(bar(", "));"], 2),
    (&["if (a) { if (b) {", "}}"], 2),
];

/// 行をまたぐコメントと文字列。2 行目からの行頭は中身なので、字下げではない。
const SPANS: &[&[&str]] = &[
    &["/* a (", "      {", "", "  */"],
    &["const s = `", "x {", "        `;"],
    &["f(`", " a`, (x) => x);"],
    &["g(); /*", "*/ h();"],
];

/// 中身の行の段。
const CONTENT: usize = usize::MAX;

/// 正しく字下げされたプログラムと、行頭が字下げかどうか。
fn program() -> impl Strategy<Value = Vec<(String, bool)>> {
    let simple = prop::sample::select(vec!["a();", "const x = 1;", "return y;", ""])
        .prop_map(|s| vec![(0, s.to_owned())]);
    let spanning = prop::sample::select(SPANS).prop_map(|lines| {
        let level = |i| if i == 0 { 0 } else { CONTENT };
        lines.iter().enumerate().map(|(i, line)| (level(i), (*line).to_owned())).collect()
    });
    let statement = prop_oneof![4 => simple, 1 => spanning];
    let nested = statement.prop_recursive(3, 40, 3, |inner| {
        let body = prop::collection::vec(inner, 0..3).prop_map(|b| b.concat());
        (prop::sample::select(BLOCKS), prop::collection::vec(body, 3)).prop_map(
            |((parts, levels), bodies)| {
                let mut out = vec![(0, parts[0].to_owned())];
                for (part, body) in parts[1..].iter().zip(bodies) {
                    out.extend(body.into_iter().map(|(level, line)| (level.saturating_add(levels), line)));
                    out.push((0, (*part).to_owned()));
                }
                out
            },
        )
    });
    prop::collection::vec(nested, 1..5).prop_map(|blocks| {
        let line = |(level, line): (usize, String)| match line.as_str() {
            _ if level == CONTENT => (line, false),
            "" => (line, true),
            _ => (" ".repeat(level * TAB) + &line, true),
        };
        blocks.concat().into_iter().map(line).collect()
    })
}

#[test]
fn string_contents_do_not_choose_tabs() {
    let lines = ["\tf(`", " a", " b`);", "{", "x", "}"];
    let out = run(&lines, 0..lines.len(), &Dialect::JAVASCRIPT, TAB);
    assert_eq!(out, ["f(`", " a", " b`);", "{", "\tx", "}"]);
}

proptest! {
    /// 字下げを剥がしても戻り、整ったものは動かず、どの範囲だけを揃えても同じになる。
    #[test]
    fn any_part_of_a_program_comes_out_the_same(
        program in program(),
        (from, to) in (any::<prop::sample::Index>(), any::<prop::sample::Index>()),
    ) {
        let (program, is_indented): (Vec<_>, Vec<_>) = program.into_iter().unzip();
        let whole: Vec<_> = program.iter().map(String::as_str).collect();
        let (from, to) = (from.index(whole.len()), to.index(whole.len()));
        let range = from.min(to)..from.max(to) + 1;
        prop_assert_eq!(&run(&whole, range.clone(), &Dialect::JAVASCRIPT, TAB), &program);
        let mut stripped = whole.clone();
        for i in range.clone().filter(|i| is_indented[*i]) {
            stripped[i] = stripped[i].trim_start();
        }
        prop_assert_eq!(&run(&stripped, range, &Dialect::JAVASCRIPT, TAB), &program);
    }

    #[test]
    fn nothing_but_indentation_changes(
        lines in prop::collection::vec("[ \\t　a{}()\\[\\]'\"`/*#\\\\あr@=:]{0,14}", 1..8),
        which in 0..8_usize,
    ) {
        let all = [
            &Dialect::C, &Dialect::JAVASCRIPT, &Dialect::GO, &Dialect::CSS, &Dialect::RUST,
            &Dialect::CSHARP, &Dialect::SWIFT, &Dialect::PHP,
        ];
        let source: Vec<_> = lines.iter().map(String::as_str).collect();
        let once = run(&source, 0..source.len(), all[which], TAB);
        let bare = |l: &str| l.trim_start_matches([' ', '\t', '\u{3000}']).to_owned();
        prop_assert_eq!(once.iter().map(|l| bare(l)).collect::<Vec<_>>(), source.iter().map(|l| bare(l)).collect::<Vec<_>>());
        let again: Vec<_> = once.iter().map(String::as_str).collect();
        prop_assert_eq!(&run(&again, 0..again.len(), all[which], TAB), &once);
    }
}

/// 閉じないものの始まりが並ぶ長い行でも、始まりごとに行末までは読まない。
#[test]
fn a_long_line_of_openings_takes_time_in_proportion() {
    let cases: [(&'static Dialect, &[&str]); 5] = [
        (&Dialect::JAVASCRIPT, &[",/[", ",/[/", "(", "(){}", ",/a"]),
        (&Dialect::CSS, &["url(", "url(//"]),
        (&Dialect::SWIFT, &["#", "#a", "(#\""]),
        (&Dialect::CPP, &["R\"\" ", "R\"", "1'"]),
        (&Dialect::RUST, &["'\\u{", "r#", "'a", "((("]),
    ];
    for (dialect, starts) in cases {
        for start in starts {
            // 閉じるものが終わりに 1 つだけあっても同じ
            for end in ["", "]", ")", "{}{}"] {
                let line =
                    start.repeat(200_000 / start.len()) + &end.repeat(if end.len() > 1 { 25_000 } else { 1 });
                let (_, took) = time(|| reindent(&Text::from(line), 0..1, dialect, TAB));
                assert!(took < Duration::from_secs(5), "{start} {end}: {took:?}");
            }
        }
    }
}

/// シェルなどの `#` は、語の初めにあるときだけコメント。語の中の `#` で読むのをやめると、後ろの括弧を見落とす。
#[test]
fn a_hash_inside_a_word_is_not_a_comment() {
    let after =
        |line: &str, dialect| newline_indent(line, "", dialect, false, TAB).inner.replace('\t', "").len();
    for line in ["name=${0##*/}", "n=${#a[@]}", "[ $# -eq 0 ] && usage", "a#b()", "x=${line%% #*}"] {
        assert_eq!(after(line, &Dialect::SHELL), 0, "{line}");
    }
    assert_eq!(after("${x#a} {", &Dialect::SHELL), TAB);
    for line in ["# (", "x # (", "x; # {", "\t# [", "a|# (", "a &&# (", "${a} # ("] {
        assert_eq!(after(line, &Dialect::SHELL), 0, "{line}");
    }
    for line in ["foo($a),# first (", "}# (", "$n = $#{$a}", "${#a}", "my $n = $#a; #("] {
        assert_eq!(after(line, &Dialect::PERL), 0, "{line}");
    }
    assert_eq!(after("x=1#(", &Dialect::HASH), 0, "ほかの言語では、どこにあってもコメント");
}

/// 何行も続く文字列の中は、書いてあるとおりに残す。
#[test]
fn the_inside_of_tripled_quotes_is_left_alone() {
    let source = |q: &str| format!("f {{\n  def s = {q}\n one {{ \"x\"\n   it's (\n{q}\n      g()\n}}");
    let expected = |q: &str| format!("f {{\n    def s = {q}\n one {{ \"x\"\n   it's (\n{q}\n    g()\n}}");
    // 引用符の続く終わりと、打ち消した引用符
    let after = |line: &str, dialect| newline_indent(line, "", dialect, false, TAB).inner.len();
    assert_eq!(after(r#"foo("""say "hi"""")"#, &Dialect::KOTLIN), 0);
    assert_eq!(after(r#"foo("""C:\""")"#, &Dialect::KOTLIN), 0, "Kotlin の `\\` は、ただの文字");
    for dialect in [&Dialect::JAVA, &Dialect::GROOVY] {
        assert_eq!(after(r#"foo("""a \""" { b""")"#, dialect), 0);
        assert_eq!(after(r#"foo("""a \\""")"#, dialect), 0);
    }
    for (dialect, quotes) in [(&Dialect::JAVA, &["\"\"\""][..]), (&Dialect::GROOVY, &["\"\"\"", "'''"])] {
        for q in quotes {
            let text = source(q);
            let all: Vec<_> = text.split('\n').collect();
            assert_eq!(run(&all, 0..all.len(), dialect, TAB).join("\n"), expected(q), "{dialect:?}");
        }
    }
    // 空の文字列は、3 つ並びの始まりではない
    let text = "f(\"\", '') {\ng()\n}";
    let all: Vec<_> = text.split('\n').collect();
    assert_eq!(run(&all, 0..3, &Dialect::GROOVY, TAB).join("\n"), "f(\"\", '') {\n    g()\n}");
}

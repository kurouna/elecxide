//! 自作の、字句だけの文法 (`crates/grammars`)。

use proptest::prelude::*;
use style::Face;
use syntax::Document;
use text::Text;

const LANGUAGES: [&str; 9] =
    ["Swift", "Verilog", "F#", "OCaml", "Crystal", "Nim", "CoffeeScript", "Apache", "Sass"];

fn read(language: &str, source: &Text) -> Document {
    let mut document = Document::new(language).expect("language");
    assert!(document.update(source.clone(), None, &|| false));
    document
}

/// `wanted` の色の語。同じ所に色が重なったら、後のものが手前に見える。
pub fn words_of<'a>(language: &str, source: &'a str, wanted: Face) -> Vec<&'a str> {
    let faces = read(language, &source.into()).faces(0..source.len());
    let seen: std::collections::BTreeMap<_, _> =
        faces.into_iter().map(|(range, face)| ((range.start, range.end), face)).collect();
    seen.into_iter().filter(|(_, face)| *face == wanted).map(|((from, to), _)| &source[from..to]).collect()
}

fn words(source: &str, wanted: Face) -> Vec<&str> {
    words_of("Swift", source, wanted)
}

/// 文字列の中の式は、ふつうの語として読む。かっこも文字列も、その中で入れ子になる。
#[test]
fn code_inside_a_string_is_code() {
    let source = r#"let s = "a \(f(x, "b \(1 + (2))") ?? nil) c" + 3"#;
    assert_eq!(words(source, Face::String), ["\"", "a ", "\"", "b ", "\"", " c", "\""]);
    assert_eq!(words(source, Face::Number), ["1", "2", "3"]);
    assert_eq!(words(source, Face::Constant), ["nil"]);
    assert_eq!(words(source, Face::Function), ["f"]);
}

#[test]
fn raw_and_long_strings_end_with_their_own_marks() {
    let raw = r###"let a = #"x " \(no) \#(yes) \n \#n"#; let b = 1"###;
    assert_eq!(words(raw, Face::String), ["#\"", "x \" \\(no) ", " \\n ", "\"#"]);
    assert_eq!(words(raw, Face::Constant), ["\\#n"]);
    assert_eq!(words(raw, Face::Keyword), ["let", "let"]);
    let long = "let a = \"\"\"\n  \"x\" \"\"\n  \"\"\"; let b = \"\"; let c = 2";
    assert_eq!(words(long, Face::Keyword), ["let"; 3]);
    assert_eq!(words(long, Face::String), ["\"\"\"", "\n  \"x\" \"\"\n  ", "\"\"\"", "\"", "\""]);
    assert_eq!(words(r#"let a = "\u{1F600}\"" ; let b = 1"#, Face::Constant), ["\\u{1F600}", "\\\""]);
}

#[test]
fn comments_are_nested() {
    let source = "/* a /* b */ let */ let x = 1 /* /**/ */ let y = 2 // /*\nlet z = 3 / 4 */ 5";
    assert_eq!(words(source, Face::Keyword), ["let"; 3]);
    assert_eq!(words(source, Face::Comment), ["/* a /* b */ let */", "/* /**/ */", "// /*"]);
}

/// 書きかけの文字列は、その行だけで終わる。中の式を閉じ忘れても同じ。
#[test]
fn an_open_string_does_not_reach_the_next_line() {
    for line in [
        r#"let a = "x"#,
        r#"let a = "x \(y"#,
        r#"let a = "x \(f("y"#,
        r#"let a = "x \(f("y \("#,
        r#"let a = "\"#,
    ] {
        let source = format!("{line}\nlet b = \"z\"\n");
        assert_eq!(words(&source, Face::Keyword), ["let"; 2], "{line}");
        assert!(words(&source, Face::String).ends_with(&["\"", "z", "\""]), "{line}");
    }
}

/// 名前に使われた予約語は、予約語の色にしない。
#[test]
fn keywords_used_as_names_are_names() {
    let source = "x.default.open(); `class`.init(); func repeat() {}; func == ()";
    assert_eq!(words(source, Face::Property), ["default"]);
    assert_eq!(words(source, Face::Function), ["open", "repeat", "=="]);
    assert_eq!(words(source, Face::Keyword), ["init", "func", "func"]);
}

#[test]
fn ranges_are_not_decimals() {
    assert_eq!(
        words("1...5 + 0..<10 + 1.5e-3 + 0xFF_0 + 1_000", Face::Number),
        ["1", "5", "0", "10", "1.5e-3", "0xFF_0", "1_000"]
    );
    assert_eq!(words("1...5", Face::Operator), ["..."]);
}

/// 行をまたげない文字列の閉じ忘れは、その行だけで終わる。
#[test]
fn an_open_string_ends_with_its_line_where_it_must() {
    for language in ["Verilog", "Crystal", "Nim", "CoffeeScript", "Apache", "Sass"] {
        let source = "a \"x\nb \"z\" 1\n";
        assert_eq!(words_of(language, source, Face::Number), ["1"], "{language}");
        assert!(words_of(language, source, Face::String).ends_with(&["\"", "z", "\""]), "{language}");
    }
}

#[test]
fn strings_of_fsharp() {
    let of = |source, face| words_of("F#", source, face);
    assert_eq!(of(r#"$"a {{b}} {1 + f {2}} c" 3"#, Face::Number), ["1", "2", "3"]);
    assert_eq!(of(r#"$"a {{b}} {1}""#, Face::String), ["$\"", "a {{b}} ", "\""]);
    assert_eq!(of(r#"$$"""a {b} {{1}} """ 2"#, Face::Number), ["1", "2"]);
    assert_eq!(of(r#"@"C:\" 1 + @"a""b" + 2"#, Face::Number), ["1", "2"]);
    assert_eq!(of("\"a\nb\" 1", Face::String), ["\"", "a\nb", "\""]);
    assert_eq!(of("(*) 1 (* (* 2 *) 3 *) 4", Face::Number), ["1", "4"]);
    assert_eq!(of(r#"'a' 'b '\n' '"' 1"#, Face::String), ["'a'", r"'\n'", "'\"'"]);
}

#[test]
fn strings_of_ocaml_end_with_their_own_names() {
    let extended = r#"{%sql|a "|} 1 {%sql b|a " |}|b} 2"#;
    assert_eq!(words_of("OCaml", extended, Face::Number), ["1", "2"]);
    let source = "{a|x |} |b} \" |a} 1 {|y |a} |} 2 { z = 3 } (* { *) 4";
    assert_eq!(words_of("OCaml", source, Face::Number), ["1", "2", "3", "4"]);
    let strings = ["{a|", "x |} |b} \" ", "|a}", "{|", "y |a} ", "|}"];
    assert_eq!(words_of("OCaml", source, Face::String), strings);
}

#[test]
fn strings_of_crystal() {
    let of = |source, face| words_of("Crystal", source, face);
    let heredoc = "a = <<-EOS\n  b \" #{1}\n  EOSX\n  EOS\nc 2 <<-'X'\n#{3}\nX\n4";
    assert_eq!(of(heredoc, Face::Number), ["1", "2", "4"]);
    assert_eq!(of(r##""#{ {1 => "}"} }" 2"##, Face::Number), ["1", "2"]);
    assert_eq!(of(r#"%w(a " b) 1 %r{"} 2"#, Face::Number), ["1", "2"]);
    assert_eq!(of(r#"%(a (b) ") 1 %r{\d{4}"} 2 %w[a [b] "] 3"#, Face::Number), ["1", "2", "3"]);
}

#[test]
fn comments_and_raw_strings_of_nim() {
    let source = "#[ 1 #[ 2 ]# 3 ]# 4 # 5\n##[ ]# 6 ]## 7 r\"\\\" 8 \"\"\"\" 9\n\"\"\" 10 fmt\"{11}{{12}}\" fmt\"\"\"\"{13}\"\"\"\" 14";
    assert_eq!(words_of("Nim", source, Face::Number), ["4", "7", "8", "10", "11", "13", "14"]);
}

/// `/` は、割り算と紛らわしくないときだけ正規表現と読む。
#[test]
fn a_regex_is_not_a_division() {
    for language in ["Crystal", "CoffeeScript", "Swift"] {
        let of = |source, face| words_of(language, source, face);
        // Swift では、後ろに字を付けられない
        let wanted = if language == "Swift" { r#"/[/"]\/x/"# } else { r#"/[/"]\/x/i"# };
        assert_eq!(of(r#"a = /[/"]\/x/i 1"#, Face::String), [wanted], "{language}");
        assert_eq!(of(r#"a = /\["/ 1"#, Face::Number), ["1"], "{language}");
        for source in ["a / 1 / b", "a/1/b", "a /= 1 / b", "a /1"] {
            assert_eq!(of(source, Face::Number), ["1"], "{language} {source}");
        }
    }
    // Swift では、`/` という名前の関数も作れる
    let strings = |source| words_of("Swift", source, Face::String).concat();
    for source in [
        "func /(a: A) { f(a / \"x\") }",
        "func /(a: A) { f(a/\"x\") }",
        "x /y) / \"x\"",
        "a /b / \"x\"",
        "#/ \"x\"",
    ] {
        assert_eq!(strings(source), "\"x\"", "{source}");
    }
    for source in ["f(a/b/c, \"x\")", "f(a/b/(c), \"x\")", "f(a/2, \"x\", 1/2)"] {
        assert_eq!(strings(source), "\"x\"", "{source}");
    }
    assert_eq!(strings("f(/\"/) { g(/\\{/, [/[)]/]) }"), "/\"//\\{//[)]/");
    assert_eq!(strings("a = #/\n \\{ \" # x\n/# 1"), "#/\n \\{ \" # x\n/#");
    assert_eq!(strings("a = ##/b/# \\/ \"/## 1"), "##/b/# \\/ \"/##");
    assert_eq!(strings("a = #/b\\/# c/# \"x\""), "#/b\\/# c/#\"x\"");
    let source = "### \" ### 1\n#### 2\n3 /// a \" #{4} /// 5 '''\n6''' 7";
    assert_eq!(words_of("CoffeeScript", source, Face::Number), ["1", "3", "4", "5", "7"]);
}

/// 書きかけの式は、文字列の外まで及ばない。
#[test]
fn an_open_expression_does_not_leave_its_string() {
    let of = |language, source, face| words_of(language, source, face);
    for (language, source) in [
        ("Swift", "a = \"\"\"\n x \\(b\n \"\"\"\nc \"z\" 1"),
        ("F#", "a = $\"x {b\nc \"z\" 1"),
        ("F#", "a = $\"x {b\"\nc \"z\" 1"),
        ("F#", "a = $\"\"\"\n x {b\n \"\"\"\nc \"z\" 1"),
        ("F#", "a = $\"\"\"x {b\"\"\"\nc \"z\" 1"),
        ("F#", "a = $\"\"\"\n<a b=\"{c\">\n\"\"\"\nc \"z\" 1"),
        ("F#", "a = $$\"\"\"x {{b} {\"\"\"\nc \"z\" 1"),
        ("Swift", "a = \"\"\"\n x \\(f(\"b)\n \"\"\"\nc \"z\" 1"),
        ("Nim", "a = fmt\"\"\"<a b=\"{\">\"\"\"\nc \"z\" 1"),
        ("Nim", "a = &\"\"\"x {b\"\"\"\nc \"z\" 1"),
        ("CoffeeScript", "a = \"\"\"x #{b\"\"\"\nc \"z\" 1"),
        ("CoffeeScript", "a = ///x #{b///\nc \"z\" 1"),
        ("Crystal", "a = %(x #{b)\nf(g)\nc \"z\" 1"),
        ("Crystal", "a = %r{x #{b}\nf(g)\nc \"z\" }\nc \"z\" 1"),
        ("Crystal", "a = <<-X\n x \\\n X\nc \"z\" 1"),
        ("Crystal", "a = <<-X\n x #{b\n #{c}\n X\nc \"z\" 1"),
        ("Crystal", "a = %(x #{b\n #{c})\nc \"z\" 1"),
        ("Nim", "a = fmt\"\"\"\n x {b\n \"\"\"\nc \"z\" 1"),
        ("CoffeeScript", "a = \"\"\"\n x #{b\n #{c}\n \"\"\"\nc \"z\" 1"),
        ("CoffeeScript", "a = \"\"\"\n x #{\"b\n \"\"\"\nc \"z\" 1"),
    ] {
        assert_eq!(of(language, source, Face::Number), ["1"], "{language} {source}");
        assert!(of(language, source, Face::String).ends_with(&["\"", "z", "\""]), "{language} {source}");
    }
}

/// 式を閉じるかっこを、ほかのトークンが飲まない。
#[test]
fn an_expression_ends_at_its_bracket_whatever_is_in_it() {
    for (language, open, close) in [
        ("Swift", "\"\\(", ")\""),
        ("F#", "$\"{", "}\""),
        ("F#", "$$\"\"\"{{", "}}\"\"\""),
        ("Crystal", "\"#{", "}\""),
        ("Nim", "fmt\"{", "}\""),
        ("CoffeeScript", "\"#{", "}\""),
        ("Apache", "\"%{", "}\""),
        ("Sass", "\"#{", "}\""),
    ] {
        for inside in ["a", "a-b", "a.b", "a.B", "a + b", "A", "a[b]", "a?", "a!", "@a", ":a", "a:b"] {
            let source = format!("{open}{inside}{close} 7");
            assert_eq!(words_of(language, &source, Face::Number), ["7"], "{source}");
        }
    }
    assert_eq!(words_of("Nim", "fmt\"{n:#x} {n:>5}\" 1", Face::Number), ["1"]);
    assert_eq!(words_of("F#", "$\"{n:F2} {a::b}\" 1", Face::Constant), [":F2"]);
    let log = r#"LogFormat "%h \"%{User-agent}i\" %b" 1"#;
    assert_eq!(words_of("Apache", log, Face::Number), ["1"]);
    assert_eq!(words_of("Apache", log, Face::Constant), ["\\\"", "%{User-agent}", "\\\""]);
}

#[test]
fn comments_of_fsharp_and_ocaml_skip_what_is_not_a_mark() {
    for language in ["F#", "OCaml"] {
        for comment in [r#"(* "(*" *)"#, r#"(* "*)" *)"#, r#"(* 5" *)"#, r#"(* " (* *)"#] {
            let source = format!("{comment}\n1");
            let wanted = if comment.ends_with("\" (* *)") { vec![] } else { vec!["1"] };
            assert_eq!(words_of(language, &source, Face::Number), wanted, "{language} {source}");
        }
    }
    assert_eq!(words_of("F#", "(* reduce (*) 1 *) 2 [|@\"C:\\\"|] 3", Face::Number), ["2", "3"]);
}

/// 定義する語と名前の間に、ほかの語が入ることがある。
#[test]
fn words_between_a_definer_and_its_name_are_passed_over() {
    let of = |language, source| words_of(language, source, Face::Function);
    assert_eq!(of("Verilog", "task automatic foo; task bar; task automatic;"), ["foo", "bar"]);
    assert_eq!(of("Crystal", "def self.create\ndef self.+(a)\ndef self\ndef end"), ["create", "+", "end"]);
    let types = words_of("OCaml", "type nonrec t = int type 'a u type", Face::Type);
    assert_eq!(types, ["t", "int", "'a", "u"]);
    let types = words_of("OCaml", "type ('a, 'b) t type nonrec +'a u", Face::Type);
    assert_eq!(types, ["('a, 'b)", "t", "+'a", "u"]);
}

proptest! {
    /// どの並びも正しい文法なので、途中から読み直しても、初めから読んだのと同じ色になる。
    #[test]
    fn reading_again_from_an_edit_is_the_same(
        language in prop::sample::select(LANGUAGES.to_vec()),
        pieces in prop::collection::vec(piece(), 0..30),
        edits in prop::collection::vec((any::<prop::sample::Index>(), 0..6usize, piece()), 1..8),
    ) {
        let mut text = Text::from(pieces.concat().as_str());
        let mut document = read(language, &text);
        for (at, len, with) in &edits {
            let at = at.index(text.len() + 1);
            let range = text.clip(at..(at + len).min(text.len()));
            let changes: Vec<_> = text.edit(&[(range, *with)]).changes().copied().collect();
            prop_assert!(document.update(text.clone(), Some(&changes), &|| false));
            prop_assert_eq!(document.faces(0..text.len()), read(language, &text).faces(0..text.len()), "{}", text);
        }
    }
}

fn piece() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec![
        "\"",
        "\"\"\"",
        "#\"",
        "\"#",
        "\\(",
        "\\#(",
        "\\",
        "(",
        ")",
        "/*",
        "*/",
        "//",
        "/",
        "*",
        "\n",
        " ",
        "let",
        "Type",
        "name",
        "日本",
        "1.5",
        "...",
        "@a",
        "#if",
        "#",
        ".",
        "😀",
        "`",
        "\\u{41}",
        "'",
        "{",
        "}",
        "{{",
        "#{",
        "{a|",
        "|a}",
        "$\"",
        "<<-A",
        "A",
        "(*",
        "*)",
        "#[",
        "]#",
        "###",
        "///",
        "a:",
        "%{",
        "%(",
        "%r{",
        "fmt\"\"\"",
        "&\"",
        "$\"\"\"",
        "{%a|",
        ":",
        "}}",
        "def",
        "self",
        "type",
        "nonrec",
        "task",
        "automatic",
        "func",
        "\n  ",
        "\n    ",
        "&",
        "=",
        "+",
        "%a",
        "@mixin",
        "url(",
        ":hover",
    ])
}

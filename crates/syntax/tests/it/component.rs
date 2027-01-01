//! 単一ファイルコンポーネント (Vue、Svelte)。

use constants::syntax::EXPRESSION_BYTES;
use proptest::prelude::*;
use style::Face;
use syntax::Document;
use text::Text;

fn read(language: &str, source: &Text) -> Document {
    let mut document = Document::new(language).expect("language");
    assert!(document.update(source.clone(), None, &|| false));
    document
}

/// 見えている色。同じ所に重なったら、後のものが手前。
fn seen(language: &str, source: &str) -> Vec<(String, Face)> {
    let mut seen: Vec<Option<Face>> = vec![None; source.len()];
    for (range, face) in read(language, &source.into()).faces(0..source.len()) {
        seen[range].fill(Some(face));
    }
    let mut words: Vec<(String, Option<Face>)> = Vec::new();
    for (at, c) in source.char_indices() {
        match words.last_mut() {
            Some((word, face)) if *face == seen[at] => word.push(c),
            _ => words.push((c.into(), seen[at])),
        }
    }
    words.into_iter().filter_map(|(word, face)| Some((word.trim().to_owned(), face?))).collect()
}

#[track_caller]
fn check(language: &str, source: &str, wanted: &[(&str, Face)]) {
    let found = seen(language, source);
    for (word, face) in wanted {
        assert!(found.iter().any(|(w, f)| w == word && f == face), "{word} {face:?}: {found:?}");
    }
}

/// 式の中の `<` と `>` を、タグの端と読まない。
#[test]
fn marks_in_an_expression_do_not_end_a_tag() {
    use Face::{Attribute, Keyword, Number, Punctuation, Tag};
    let svelte = "<A b={() => x > 1} c={d < 2}>{#if a < 3 && e}<i f={4}></i>{/if}</A>";
    let tags = [("A", Tag), ("i", Tag), ("b", Attribute), ("c", Attribute), ("f", Attribute)];
    let code = [("1", Number), ("2", Number), ("3", Number), ("#if", Keyword), ("/if", Keyword)];
    check("Svelte", svelte, &[&tags[..], &code].concat());
    let vue = "<p>{{ a < 1 ? '</p>' : b }}</p><i v-if=\"c > 2\" :d='3' @e=\"f(4)\" #g=\"{ h }\" i=\"5\"></i>";
    let wanted = [("p", Tag), ("i", Tag), ("1", Number), ("2", Number), ("3", Number), ("4", Number)];
    check(
        "Vue",
        vue,
        &[&wanted[..], &[("'</p>'", Face::String), (">{{", Punctuation), ("5", Face::String)]].concat(),
    );
}

#[test]
fn braces_of_strings_and_inner_objects_do_not_end_an_expression() {
    for inside in
        ["{ a: '}' }", "`${{ a }}}`", "/* } */ 1", "f({ a: { b } }, \"}\")", "a.b(/[/}\"]/g)", "a / b / c"]
    {
        let source = format!("<i a={{{inside}}} b=\"1\">{{{inside}}}</i><b c={{9}}></b>");
        check("Svelte", &source, &[("b", Face::Attribute), ("b", Face::Tag), ("9", Face::Number)]);
    }
}

#[test]
fn a_mustache_may_have_quotes_in_a_regex_and_marks_in_a_comment() {
    let source = "{{ a.b(/\"/g, 1) }}{{ 2 /* </p> */ }}{{ `${3}` }}<i></i>";
    let numbers = [("1", Face::Number), ("2", Face::Number), ("3", Face::Number), ("i", Face::Tag)];
    check("Vue", source, &numbers);
}

#[test]
fn commands_of_svelte_are_keywords() {
    let source =
        "{#each a as { b }, i (b.id)}{:else if c}{/each }{#await p then v}{:catch e}{/await}{@html d}";
    let found = seen("Svelte", source);
    let keywords: Vec<_> =
        found.iter().filter(|(_, face)| *face == Face::Keyword).map(|(w, _)| &**w).collect();
    let wanted = ["#each", "as", ":else if", "/each", "#await", "then", ":catch", "/await", "@html"];
    assert_eq!(keywords, wanted);
}

/// 語の途中では切らない。
#[test]
fn words_are_not_cut_in_the_middle() {
    let words = |language, source| {
        let found = seen(language, source).into_iter();
        found.filter(|(_, face)| *face == Face::Keyword).map(|(w, _)| w).collect::<Vec<_>>()
    };
    assert_eq!(words("Svelte", "{#if a}{:else ifx}{/if}"), ["#if", ":else", "/if"]);
    assert_eq!(words("Svelte", "{#if a}{:else if(x)}{/if}"), ["#if", ":else if", "/if"]);
    // 何行にもわたる文字列の中の語では分けない
    assert_eq!(words("Svelte", "{#each f(a, `x`) as b}{/each}"), ["#each", "as", "/each"]);
    assert_eq!(words("Svelte", "{#each `\n as x` + a as b}{/each}"), ["#each", "as", "/each"]);
    assert_eq!(words("Svelte", "{#each a // c\nas b}{/each}"), ["#each", "as", "/each"]);
    // 文字列の中の式の、さらに中の文字列と、注釈と正規表現の中の語は、数えない
    for list in [
        "`${`a`} as b`",
        "`${f({ a: `${1} as c` })} as b`",
        "a /* as b */",
        "a.split(/ as /)",
        "a // as b\n",
        "a // b\n ",
        "a /* ( */",
        "'\\' as b'",
    ] {
        let source = format!("{{#each {list} as item}}{{/each}}");
        let at = source.rfind(" as item").expect("as") + 1;
        let found = read("Svelte", &source.as_str().into()).faces(0..source.len());
        let here: Vec<_> =
            found.iter().filter(|(r, f)| *f == Face::Keyword && &source[r.clone()] == "as").collect();
        assert!(here.iter().all(|(r, _)| r.start == at) && !here.is_empty(), "{list}: {here:?}");
    }
    for language in ["Vue", "Svelte"] {
        let source = "<script>let a = '</scripture>'; let b = 1</SCRIPT ><i></i>";
        check(language, source, &[("1", Face::Number), ("i", Face::Tag)]);
    }
}

/// 言語は `lang` で決まる。知らない言語には色を付けない。
#[test]
fn the_language_of_a_block_is_read_from_its_tag() {
    for language in ["Vue", "Svelte"] {
        check(language, "<script>let a = 1</script>", &[("let", Face::Keyword), ("1", Face::Number)]);
        let ts = "<script setup lang=\"ts\">interface A { b: number }</script>";
        check(language, ts, &[("interface", Face::Keyword), ("number", Face::Type)]);
        check(language, "<style scoped>a { color: red }</style>", &[("color", Face::Property)]);
        check(language, "<style lang='scss'>$a: 1px;</style>", &[("$a", Face::Variable)]);
        let sass = "<style lang=\"sass\">\n  .a\n    // x\n      b: y\n    color: $c\n</style><i>";
        check(language, sass, &[("color", Face::Property), ("$c", Face::Variable), ("i", Face::Tag)]);
        assert!(seen(language, sass).contains(&("// x\n      b: y".to_owned(), Face::Comment)));
        let found = seen(language, "<style lang=\"stylus\">a\n  color 1px</style>");
        assert!(!found.iter().any(|(word, _)| word.contains("1px")), "{found:?}");
    }
}

/// 閉じ忘れた `{` は、後ろの色を変えない。たくさんあっても遅くならない。
#[test]
fn an_open_brace_does_not_reach_the_rest() {
    // 改ページも、タグの中の空白
    check("Svelte", "<a\u{c}b><i>", &[("b", Face::Attribute), ("i", Face::Tag)]);
    let source = format!("<p>{{a</p>{}<i b={{1}}></i>", " ".repeat(EXPRESSION_BYTES));
    check("Svelte", &source, &[("i", Face::Tag), ("1", Face::Number)]);
    // すぐ後ろに、ほかの式の終わりがあっても
    let after = "</p><div class=\"x\"></div><p>{{ b }}</p><script>f({a:{c:1}})</script>";
    check(
        "Vue",
        &format!("<p>{{{{ na{after}"),
        &[("div", Face::Tag), ("x", Face::String), ("1", Face::Number)],
    );
    check(
        "Svelte",
        &format!("{{#if a}}<p>{{na{after}{{/if}}"),
        &[("div", Face::Tag), ("/if", Face::Keyword)],
    );
    for piece in ["{", "{=/[", "{'"] {
        let source = Text::from(piece.repeat(1024 * 1024 / piece.len()).as_str());
        stopwatch::within(std::time::Duration::from_secs(5), || read("Svelte", &source));
    }
}

/// 閉じていない所は、終わりまで続くものとして読む。大きくても遅くならない。
#[test]
fn unclosed_blocks_reach_the_end() {
    let limit = std::time::Duration::from_secs(5);
    for head in ["<script>", "<style>", "<!--", "<template><p class=\"", "{{ "] {
        for language in ["Vue", "Svelte"] {
            let source = Text::from(format!("<i></i>{head}{}", "let a = 1;\n".repeat(100_000)).as_str());
            stopwatch::within(limit, || read(language, &source));
        }
    }
    check("Vue", "<i></i><script>let a = 1", &[("i", Face::Tag), ("let", Face::Keyword)]);
    // 色を付けるのは、この大きさまで。超えたら、ほかの所だけに付ける
    let long = format!("<i></i><script>{}</script><b></b>", "let a = 1;\n".repeat(7000));
    check("Vue", &long, &[("i", Face::Tag), ("b", Face::Tag)]);
}

proptest! {
    /// どんな字の並びでも読み終わり、本文の外に色を付けない。
    #[test]
    fn any_text_is_read_to_its_end(
        language in prop::sample::select(vec!["Vue", "Svelte"]),
        pieces in prop::collection::vec(scrap(), 0..40),
    ) {
        let source = pieces.concat();
        let faces = read(language, &source.as_str().into()).faces(0..source.len());
        prop_assert!(faces.iter().all(|(range, _)| source.get(range.clone()).is_some()), "{}", source);
    }

    /// 途中から読み直しても、初めから読んだのと同じ色になる。隠す所は、編集した所より後ろでも変わる。
    #[test]
    fn reading_again_from_an_edit_is_the_same(
        language in prop::sample::select(vec!["Vue", "Svelte"]),
        pieces in prop::collection::vec(piece(), 0..12),
        edits in prop::collection::vec((any::<prop::sample::Index>(), piece()), 1..6),
    ) {
        let mut pieces = pieces;
        let mut text = Text::from(pieces.concat().as_str());
        let mut document = read(language, &text);
        for (at, with) in &edits {
            let at = at.index(pieces.len() + 1);
            let start: usize = pieces[..at].iter().map(|piece| piece.len()).sum();
            pieces.insert(at, with);
            let changes: Vec<_> = text.edit(&[(start..start, *with)]).changes().copied().collect();
            prop_assert!(document.update(text.clone(), Some(&changes), &|| false));
            prop_assert_eq!(document.faces(0..text.len()), read(language, &text).faces(0..text.len()), "{}", text);
        }
    }
}

fn piece() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec![
        "<p>a</p>",
        "{#if a < b}",
        "{/if}",
        "{{ a < b }}",
        "<i c={d > 1}></i>",
        "<i :c=\"d > 1\"/>",
        "日本",
        "\n",
        "<script>let a = 1</script>",
        "<style>a { b: c }</style>",
        "<!-- { -->",
        "{",
        "}",
        "x",
    ])
}

fn scrap() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec![
        "<",
        ">",
        "/",
        "=",
        "\"",
        "'",
        "`",
        "\\",
        "{",
        "}",
        "{{",
        "}}",
        "$",
        "#each",
        "as",
        " ",
        "\n",
        "\u{c}",
        "a",
        "日",
        ":a",
        "v-for",
        "in",
        "lang",
        "<script",
        "</script>",
        "<style",
        "<!--",
        "-->",
        "//",
        "/*",
        "*/",
        "[",
        "(",
    ])
}

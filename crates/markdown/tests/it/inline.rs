//! 飾りとリンク。

use document::{Block, Content, Rich};
use proptest::prelude::*;
use style::Face;

use super::{paragraph, read, shape};

/// 飾りの付いた文字。
fn spans(source: &str) -> Vec<(String, Face)> {
    let found = paragraph(source);
    found.spans.iter().map(|(at, face)| (found.text[at.clone()].to_owned(), *face)).collect()
}

#[test]
fn words_are_decorated() {
    use Face::{Code, Emphasis, Link, Strike, Strong};
    let one = |text: &str, face| vec![(text.to_owned(), face)];
    assert_eq!(spans("a **b** c"), one("b", Strong));
    assert_eq!(spans("a *b* c"), one("b", Emphasis));
    assert_eq!(spans("a ~~b~~ c"), one("b", Strike));
    assert_eq!(spans("a `b` c"), one("b", Code));
    assert_eq!(spans("[b](c)"), one("b", Link));
    let nested = spans("**a `b`**");
    assert_eq!(nested, [("a b".to_owned(), Strong), ("b".to_owned(), Code)], "内側ほど手前");
}

#[test]
fn html_decorates_words_too() {
    use Face::{Code, Emphasis, Link, Strong};
    let one = |text: &str, face| vec![(text.to_owned(), face)];
    assert_eq!(spans("a <b>b</b> c"), one("b", Strong));
    assert_eq!(spans("a <EM>b</EM> c"), one("b", Emphasis));
    assert_eq!(spans("a <kbd>b</kbd> c"), one("b", Code));
    assert_eq!(spans("a <b>b"), one("b", Strong), "閉じ忘れは、段落の終わりまで");
    assert_eq!(spans("a</b> c"), []);
    // 閉じる順がずれていても、それぞれの範囲を保つ
    assert_eq!(spans("<b>x *y</b> z*"), [("x y".to_owned(), Strong), ("y z".to_owned(), Emphasis)]);
    let found = paragraph("see <a href=\"x.md\">it</a>, <a href=''>no</a>");
    assert_eq!((&*found.text, &*found.links), ("see it, no", &[(4..6, "x.md".to_owned())][..]));
    assert_eq!(found.spans, [(4..6, Link)]);
}

/// 字の高さは変えられないので、印で分ける。そうしないと、違う数に読める。
#[test]
fn raised_words_have_a_mark() {
    assert_eq!(paragraph("10<sup>9</sup> H<sub>2</sub>O").text, "10^9 H_2O");
    assert_eq!(shape("<p>10<sup>9</sup></p>"), "p(10^9)");
}

#[test]
fn a_bare_address_is_a_link() {
    for (source, expected) in [
        ("see https://a.example/x?y=1#z.", vec![("https://a.example/x?y=1#z", "https://a.example/x?y=1#z")]),
        (
            "www.a.example, HTTP://b.example",
            vec![("www.a.example", "http://www.a.example"), ("HTTP://b.example", "HTTP://b.example")],
        ),
        ("(https://a.example/b_(c))", vec![("https://a.example/b_(c)", "https://a.example/b_(c)")]),
        ("（https://a.example）を見る", vec![("https://a.example", "https://a.example")]),
        ("https://a.example/設定。次", vec![("https://a.example/設定", "https://a.example/設定")]),
        ("**https://a.example**", vec![("https://a.example", "https://a.example")]),
        ("`https://a.example` xhttps://b.example a@www.c.example https:// www.", vec![]),
        ("[https://a.example](b)", vec![("https://a.example", "b")]),
        (
            "[a](b) https://c.example [d](e)",
            vec![("a", "b"), ("https://c.example", "https://c.example"), ("d", "e")],
        ),
    ] {
        let found = paragraph(source);
        let links: Vec<_> = found.links.iter().map(|(at, to)| (&found.text[at.clone()], &**to)).collect();
        assert_eq!(links, expected, "{source}");
    }
    let heading = read("# https://a.example\n\n| www.b.example |\n|---|\n");
    let mut links = Vec::new();
    each_rich(&heading.blocks, &mut |text| links.extend(text.links.iter().map(|(_, to)| to.clone())));
    assert_eq!(links, ["https://a.example", "http://www.b.example"]);
}

#[test]
fn links_keep_their_targets() {
    let found = paragraph("[a](x.md) <https://example.com> [b][r]\n\n[r]: https://b.example\n");
    let links: Vec<_> = found.links.iter().map(|(at, to)| (&found.text[at.clone()], to.as_str())).collect();
    let bare = "https://example.com";
    assert_eq!(links, [("a", "x.md"), (bare, bare), ("b", "https://b.example")]);
    // 画像は、代わりの文字から開ける。リンクの中なら、そのリンク
    assert_eq!(paragraph("see ![a](a.png)").links, [(4..5, "a.png".to_owned())]);
    assert_eq!(paragraph("x [![a](a.png)](b)").links, [(2..3, "b".to_owned())]);
}

#[test]
fn a_folded_line_is_joined() {
    for (source, joined) in [
        ("one\ntwo", "one two"),
        ("日本\n語", "日本語"),
        ("日本\nabc", "日本 abc"),
        ("one  \ntwo", "one\ntwo"),
        ("one\\\ntwo", "one\ntwo"),
        ("日本\n**語**", "日本語"),
        ("日本 \n[語](a)", "日本語"),
        ("**日本**\n`a`", "日本 a"),
    ] {
        assert_eq!(paragraph(source).text, joined, "{source:?}");
    }
}

#[test]
fn headings_have_the_names_of_github() {
    let ids = |source: &str| -> Vec<String> { read(source).blocks.into_iter().flat_map(|b| b.ids).collect() };
    for (heading, id) in [
        ("Basics", "basics"),
        ("Basics / 基本", "basics--基本"),
        ("Windows & Buffers", "windows--buffers"),
        ("C-x C-f", "c-x-c-f"),
        ("a-b_c", "a-b_c"),
        ("a.b,c:d;e!f?g", "abcdefg"),
        ("(paren) [bracket] {brace}", "paren-bracket-brace"),
        ("目次", "目次"),
        ("`code` *x*", "code-x"),
    ] {
        assert_eq!(ids(&format!("# {heading}\n")), [id], "{heading}");
    }
    assert_eq!(ids("# Files\n## Files\n# Other\n# Files\n"), ["files", "files-1", "other", "files-2"]);
}

#[test]
fn unknown_markup_is_left_as_text() {
    assert_eq!(shape("a < b & c > d"), "p(a < b & c > d)");
    assert_eq!(shape("**a"), "p(**a)");
}

/// 画像の説明は、ただの文字。中に書いた画像とリンクは、開く先を持たない。
#[test]
fn the_label_of_an_image_is_only_words() {
    assert_eq!(shape("![outer ![inner](b.png)](a.png)"), "img(outer inner=a.png)");
    assert_eq!(shape("![outer [inner](b.md)](a.png)"), "img(outer inner=a.png)");
    assert_eq!(shape("# ![outer ![inner](b.png)](a.png)"), "h1(outer inner)");
}

/// 押した所のリンクは二分探索で探すので、重なってはいけない。
fn assert_apart(text: &Rich) {
    let mut end = 0;
    for (at, _) in &text.links {
        assert!(end <= at.start && at.start < at.end && at.end <= text.text.len(), "{text:?}");
        end = at.end;
    }
}

fn each_rich(blocks: &[Block], visit: &mut dyn FnMut(&Rich)) {
    for block in blocks {
        match &block.content {
            Content::Heading { text, .. } | Content::Paragraph(text) | Content::Figure { text, .. } => {
                visit(text)
            }
            Content::Quote(blocks) | Content::Group(blocks) => each_rich(blocks, visit),
            Content::List { items, .. } => items.iter().for_each(|i| each_rich(&i.blocks, visit)),
            Content::Table { rows, .. } => rows.iter().flat_map(|r| &r.cells).for_each(&mut *visit),
            _ => {}
        }
    }
}

#[test]
fn links_never_overlap() {
    let nested = "![outer ![inner](b.png) [c](d)](a.png)";
    for source in [
        format!("# {nested}"),
        format!("| {nested} | b |\n|---|---|\n| {nested} | [x ![a](b)[^n]](c) |\n\n[^n]: n"),
        format!("x {nested}"),
        "[a[^n] ![b](c)](d) ![e[^n]](f)\n\n[^n]: n".into(),
    ] {
        each_rich(&read(&source).blocks, &mut assert_apart);
    }
}

proptest! {
    #[test]
    fn links_never_overlap_in_anything(
        parts in prop::collection::vec(
            prop::sample::select(vec!["![", "[", "](a)", "]", "[^n]", "<b>", "<br>", "**", "`", " ", "x", "漢", "|", "\n", "<img src=c>", "<a href=d>", "</a>", "</b>", "<h2>", "https://e.example ", "www.f.example"]),
            0..24,
        )
    ) {
        let source = format!("{}\n\n[^n]: n", parts.concat());
        each_rich(&read(&source).blocks, &mut assert_apart);
        each_rich(&read(&format!("|a|b|\n|-|-|\n|{source}")).blocks, &mut assert_apart);
    }
}

#[test]
fn only_the_line_break_of_html_breaks_a_line() {
    for (source, expected) in [
        ("<span>a<br>b</span>", "p(a\nb)"),
        ("x <span>a<br>b</span>", "p(x a\nb)"),
        ("| <span>a<br>b</span> |\n|---|", "table(a\nb)"),
        ("a<br><div>x</div>", "p(a\nx)"),
        ("<br><div>x</div>", "p(x)"),
        ("<div>a<br>b</div>", "p(a\nb)"),
        ("<div>\na<br/>\nb\n</div>", "p(a\nb)"),
        ("<p>a</p><p>b</p>", "p(a) p(b)"),
        ("<div>foo<b>bar</b>, baz\n日本\n語</div>", "p(foobar, baz 日本語)"),
    ] {
        assert_eq!(shape(source), expected, "{source:?}");
    }
}

fn ids(source: &str) -> Vec<String> {
    read(source).blocks.into_iter().flat_map(|b| b.ids).collect()
}

#[test]
fn two_headings_never_share_a_name() {
    assert_eq!(ids("# a\n# a\n# a-1\n"), ["a", "a-1", "a-1-1"]);
    assert_eq!(ids("# a-1\n# a\n# a\n"), ["a-1", "a", "a-2"]);
}

#[test]
fn wide_marks_are_not_a_part_of_a_name() {
    for (heading, id) in [
        ("設定（基本）", "設定基本"),
        ("保存、終了。", "保存終了"),
        ("検索・置換", "検索置換"),
        ("「引用」：補足！", "引用補足"),
        ("カーソル〜々ー〇＿", "カーソル々ー〇＿"),
        ("全角　空白", "全角空白"),
        ("① x² ½ Ⅷ", "-x--ⅷ"),
        ("🚀 Start", "-start"),
        ("a – b — c", "a--b--c"),
        ("café naïve", "café-naïve"),
        ("ＡＢＣ１２", "ａｂｃ１２"),
        ("![logo](a.png) Name", "-name"),
    ] {
        assert_eq!(ids(&format!("# {heading}\n")), [id], "{heading}");
    }
}

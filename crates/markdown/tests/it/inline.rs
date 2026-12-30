//! 飾りとリンク。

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
        ("日本\n**語**", "日本 語"),
    ] {
        assert_eq!(paragraph(source).text, joined, "{source:?}");
    }
}

#[test]
fn headings_have_the_names_of_github() {
    let ids =
        |source: &str| -> Vec<String> { read(source).blocks.into_iter().filter_map(|b| b.id).collect() };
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

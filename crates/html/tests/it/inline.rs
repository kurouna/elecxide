//! 飾り、リンク、空白、文字参照。

use style::Face::{self, Code, Emphasis, Link, Strike, Strong};

use super::{assert_shapes, paragraph, read, shape};

fn spans(source: &str) -> Vec<(String, Face)> {
    let found = paragraph(source);
    found.spans.iter().map(|(at, face)| (found.text[at.clone()].to_owned(), *face)).collect()
}

#[test]
fn words_are_decorated() {
    for (names, face) in [
        (&["b", "strong"][..], Strong),
        (&["i", "em", "cite", "var", "dfn"], Emphasis),
        (&["code", "kbd", "samp", "tt"], Code),
        (&["s", "del", "strike"], Strike),
    ] {
        for name in names {
            let source = format!("a <{name}> b</{name}> c");
            assert_eq!(spans(&source), [("b".to_owned(), face)], "{name}");
        }
    }
    let nested = spans("<b>a <code>b</code></b>");
    assert_eq!(nested, [("a b".to_owned(), Strong), ("b".to_owned(), Code)], "内側ほど手前");
    assert_eq!(spans("<b>a<b>b</b>c</b>d"), [("abc".to_owned(), Strong)]);
    assert_eq!(spans("<b>a<i>b</b>c</i>d"), [("ab".to_owned(), Strong), ("bc".to_owned(), Emphasis)]);
    assert_eq!(spans("<details><summary>a</summary></details>"), [("a".to_owned(), Strong)]);
}

/// 閉じ忘れた飾りは、ブラウザでも次の段落に続く。
#[test]
fn some_decorations_go_on_past_a_paragraph() {
    let found = |source: &str| -> Vec<usize> {
        let mut found = Vec::new();
        super::each_rich(&read(source).blocks, &mut |text| found.push(text.spans.len()));
        found
    };
    assert_eq!(found("<p><b>a</p><p>b</b> c</p><p>d</p>"), [1, 1, 0]);
    assert_eq!(found("<p><kbd>a</p><p>b</p>"), [1, 0]);
    assert_eq!(found("<table><tr><th><b>a<th>b<tr><td>c<td>d</table>e"), [1, 0, 0, 0, 0]);
}

#[test]
fn links_keep_their_targets() {
    let links = |source: &str| -> Vec<(String, String)> {
        let found = paragraph(source);
        found.links.iter().map(|(at, to)| (found.text[at.clone()].to_owned(), to.clone())).collect()
    };
    let one = |text: &str, to: &str| vec![(text.to_owned(), to.to_owned())];
    assert_eq!(links("x <a href=' a.html?b=1&amp;c=2 '> a <b>b</b></a> c"), one("a b", "a.html?b=1&c=2"));
    assert_eq!(
        links("<a href=https://example.com/>a</a>"),
        one("a", "https://example.com/"),
        "`/` は値の一部"
    );
    assert_eq!(links("<a href=?a=1&copy=2>a</a>"), one("a", "?a=1&copy=2"));
    assert_eq!(links("<a href=x>a<a href=y>b</a>c"), [one("a", "x"), one("b", "y")].concat());
    assert_eq!(links("see <img src=a.png alt=a>"), one("a", "a.png"));
    assert_eq!(links("x <a href=b>c <img src=a.png alt=a></a>"), one("c a", "b"));
    assert_eq!(links("<a>a</a> <a href=''>b</a>"), []);
    assert_eq!(spans("<a href=x>a</a>"), [("a".to_owned(), Link)]);
}

#[test]
fn spaces_are_joined() {
    assert_shapes(&[
        ("<p>\n  a \t b\n  c  </p>", "p(a b c)"),
        ("a <b> b </b> c", "p(a b c)"),
        ("a<span> </span>b", "p(a b)"),
        ("日本\n語", "p(日本語)"),
        ("日本\n<b>語</b>\n文", "p(日本語文)"),
        ("日本 語", "p(日本 語)"),
        ("日本\nabc", "p(日本 abc)"),
        ("a&nbsp; b", "p(a\u{a0} b)"),
        ("全\u{3000}角", "p(全\u{3000}角)"),
        ("a &#32; b&#10;c", "p(a b c)"),
        ("a  <br>  b<br><br>c<br>", "p(a\nb\n\nc)"),
        ("<br><br>a", "p(a)"),
        ("<p>&nbsp;</p>a", "p(a)"),
    ]);
}

#[test]
fn small_parts_are_told_apart() {
    assert_shapes(&[
        ("<select><option>a<option>b</select><button>c</button><label>d</label>", "p(a b c d)"),
        ("<input type=submit value=Go> <input value=x> <input type=hidden value=y>", "p(Go)"),
        ("<ruby>漢字<rp>(</rp><rt>かんじ</rt><rp>)</rp></ruby>を", "p(漢字(かんじ)を)"),
        ("<ruby>漢<rt>かん</ruby>を", "p(漢(かん)を)"),
        ("<q>a</q> b", "p(“a” b)"),
        ("10<sup>9</sup> H<sub>2</sub>O", "p(10^9 H_2O)"),
        ("<textarea><b>a</b> &amp;</textarea>b", "p(<b>a</b> &b)"),
    ]);
}

#[test]
fn references_become_characters() {
    for (source, expected) in [
        ("&lt;&gt;&amp;&quot;&apos;", "<>&\"'"),
        ("&amp;lt;", "&lt;"),
        ("&copy;&yen;&times;&eacute;&Eacute;&yuml;", "©¥×éÉÿ"),
        ("&hellip;&mdash;&rarr;&alpha;&hearts;", "…—→α♥"),
        ("&#169;&#xA9;&#Xa9;&#169 x", "©©©© x"),
        ("&#x1F600;&#128512;", "😀😀"),
        ("&#150;", "–"),
        ("&#0;&#xD800;&#x110000;&#99999999999999999999;", "\u{fffd}\u{fffd}\u{fffd}\u{fffd}"),
        ("&copy a &lt b", "© a < b"),
        ("&hellip a &unknown; &; & &# &#x; &#z", "&hellip a &unknown; &; & &# &#x; &#z"),
    ] {
        assert_eq!(paragraph(source).text, expected, "{source}");
    }
}

#[test]
fn an_open_mark_can_be_a_character() {
    assert_eq!(shape("a < b <3 << c <"), "p(a < b <3 << c <)");
}

/// 番号で書いた CR も、見せる本文には入らない。バッファの改行は、いつも LF。
#[test]
fn a_carriage_return_by_number_never_reaches_the_text() {
    for source in [
        "a&#13;b",
        "<b>&#13;</b>b",
        "<pre>a&#13;&#10;b</pre>",
        "<code>a&#13;b</code>",
        "<img src=\"a&#13;b\">",
        "<img alt=\"a&#13;b\" src=c>",
        "<a href=\"a&#13;b\">c</a>",
        "<table><tr><td>a&#13;b</table>",
        "<ul><li>a&#13;b</ul>",
    ] {
        let sheet = document::typeset(&read(source));
        assert!(!sheet.text.contains('\r'), "{source:?}: {:?}", sheet.text);
    }
}

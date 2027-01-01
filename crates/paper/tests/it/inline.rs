use document::{Block, Content, Document, Rich};
use proptest::prelude::*;
use style::Face;

use crate::{body, markdown, plain};

fn paragraph(rich: Rich) -> String {
    let html = body(&Document { blocks: vec![Block::new(0, Content::Paragraph(rich))] });
    html.trim_end().strip_prefix("<p>").and_then(|s| s.strip_suffix("</p>")).expect("a paragraph").to_owned()
}

#[test]
fn marks_are_written_as_characters() {
    let html = paragraph(Rich::plain("<b>&\"'\r\0日本"));
    assert_eq!(html, "&lt;b&gt;&amp;&quot;&#39;&#13;\u{fffd}日本");
}

#[test]
fn decorations_can_overlap() {
    let spans = vec![(0..3, Face::Strong), (1..4, Face::Emphasis), (2..3, Face::Code)];
    let html = paragraph(Rich { spans, ..Rich::plain("abcd") });
    let expected = "<span style=\"font-weight:bold;\">a</span>\
        <span style=\"font-weight:bold;font-style:italic;\">b</span>\
        <code style=\"font-weight:bold;font-style:italic;\">c</code>\
        <span style=\"font-style:italic;\">d</span>";
    assert_eq!(html, expected);
}

/// 範囲が本文に合っていなくても、落ちず、文字は 1 つも失わない。
#[test]
fn odd_ranges_do_no_harm() {
    let text = "日本a語";
    #[expect(clippy::reversed_empty_ranges, reason = "逆さの範囲を渡す")]
    let odd = [1..2, 4..1, 5..99, 50..60, 0..0, 2..7];
    for first in &odd {
        for second in &odd {
            let spans = vec![(first.clone(), Face::Strong), (second.clone(), Face::Code)];
            let links = vec![(second.clone(), "https://example.com".to_owned())];
            let html = paragraph(Rich { spans, links, ..Rich::plain(text) });
            let mut is_mark = false;
            let shown: String = html
                .chars()
                .filter(|c| {
                    let was = is_mark;
                    is_mark = (was || *c == '<') && *c != '>';
                    !was && !is_mark
                })
                .collect();
            assert_eq!(shown, text, "{html}");
        }
    }
}

/// 途中の飾りで切れない。
#[test]
fn a_link_is_one_link() {
    let html = paragraph(Rich {
        spans: vec![(1..2, Face::Strong)],
        links: vec![(0..3, "https://a.com/?a=1&b=\"".into())],
        ..Rich::plain("abc d")
    });
    let link = "<a href=\"https://a.com/?a=1&amp;b=&quot;\">";
    assert_eq!(html, format!("{link}a<span style=\"font-weight:bold;\">b</span>c</a> d"));
}

/// ファイルを指すものは、書き出しに使ったフォルダの名前になって残る。
#[test]
fn only_what_others_can_open_is_linked() {
    let link = |to: &str| paragraph(Rich { links: vec![(0..1, to.into())], ..Rich::plain("a") });
    for to in ["#b", "http://a", "HTTPS://a", "mailto:a@b"] {
        assert_eq!(link(to), format!("<a href=\"{to}\">a</a>"));
    }
    for to in ["b.md", "/b", "C:\\b", "file:///b", "javascript:x", "data:text/html,x", "\\\\h\\b", "", "日"]
    {
        assert_eq!(link(to), "a", "{to}");
    }
}

#[test]
fn neighbouring_links_stay_apart() {
    let links = vec![(0..1, "#a".into()), (1..2, "b.md".into()), (2..3, "#a".into())];
    assert_eq!(paragraph(Rich { links, ..Rich::plain("abc") }), "<a href=\"#a\">a</a>b<a href=\"#a\">c</a>");
}

/// ブラウザが読む文字に戻す。
fn read_back(html: &str) -> String {
    let marks =
        [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&#13;", "\r"), ("&amp;", "&")];
    marks.iter().fold(html.to_owned(), |text, (from, to)| text.replace(from, to))
}

proptest! {
    /// どんな文字も `<pre>` から抜け出さず、元のまま読める。
    #[test]
    fn plain_text_comes_back(text in r#"([a-z<>&"'/ \n\r]|</pre>|<script>|&amp;|日本){0,30}"#) {
        let html = plain(&text);
        let inside = html.strip_prefix("<pre class=\"plain\">\n").and_then(|s| s.strip_suffix("</pre>\n"));
        let inside = inside.expect("one pre");
        prop_assert!(!inside.contains('<'));
        prop_assert_eq!(read_back(inside), text);
    }

    /// 何を書いても、開いたものは閉じる。
    #[test]
    fn every_element_is_closed(source in r"([a-z*_`#>|\-\[\]()<!\n ]|- |1\. |\| a \| b \|\n|\|--\|--\|\n|\[a\]\(#b\)|```\n|日本){0,60}") {
        let html = markdown(&source);
        let mut open = Vec::new();
        for tag in html.split('<').skip(1).map(|rest| rest.split('>').next().unwrap_or_default()) {
            match tag.strip_prefix('/') {
                Some(name) => prop_assert_eq!(open.pop(), Some(name.to_owned()), "{}", html),
                None => {
                    let name = tag.split(' ').next().unwrap_or_default();
                    open.extend((!["hr", "img"].contains(&name)).then(|| name.to_owned()));
                }
            }
        }
        prop_assert!(open.is_empty(), "{open:?}: {html}");
    }
}

proptest! {
    /// 1 文字ずつ見た目を求めて、同じものをつないだ結果と同じになる。
    #[test]
    fn every_letter_looks_as_it_was_marked(
        spans in prop::collection::vec((0usize..12, 0usize..12, 0usize..4), 0..8),
    ) {
        const FACES: [Face; 4] = [Face::Strong, Face::Emphasis, Face::Code, Face::Link];
        let text = "abcdefgh";
        let spans: Vec<_> = spans.into_iter().map(|(at, len, face)| (at..at + len, FACES[face])).collect();
        let alone = |at: usize| {
            let over = spans.iter().filter(|(range, _)| range.contains(&at));
            let spans = over.map(|(_, face)| (0..1, *face)).collect();
            paragraph(Rich { spans, ..Rich::plain("@") })
        };
        let looks: Vec<_> = (0..text.len()).map(|at| (at, alone(at))).collect();
        let expected: String = looks
            .chunk_by(|a, b| a.1 == b.1)
            .map(|run| run[0].1.replace('@', &text[run[0].0..run[0].0 + run.len()]))
            .collect();
        prop_assert_eq!(paragraph(Rich { spans, ..Rich::plain(text) }), expected);
    }
}

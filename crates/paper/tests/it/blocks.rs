use std::sync::Arc;

use constants::paper::MAX_PICTURES_BYTES;
use document::{Align, Block, Content, Document, Picture, Rich, TableRow};
use paper::{Body, Page, Usage, html};
use style::Face;

use crate::{A4, body, markdown, plain};

fn only(content: Content) -> String {
    body(&Document { blocks: vec![Block::new(0, content)] })
}

/// 読む側は、`<pre>` のすぐ後の改行を 1 つ捨てる。
#[test]
fn the_first_empty_line_is_kept() {
    assert_eq!(plain("\na"), "<pre class=\"plain\">\n\na</pre>\n");
    assert_eq!(markdown("```\n\na\n```"), "<pre>\n\na</pre>\n");
}

#[test]
fn headings_keep_their_level() {
    assert_eq!(markdown("# a"), "<h1><span id=\"a\"></span>a</h1>\n");
    assert_eq!(only(Content::Heading { level: 9, text: Rich::plain("a") }), "<h6>a</h6>\n");
    assert_eq!(only(Content::Heading { level: 0, text: Rich::plain("a") }), "<h1>a</h1>\n");
}

#[test]
fn lists() {
    assert_eq!(
        markdown("3. a\n4. b"),
        "<ol class=\"tight\" start=\"3\">\n<li><p>a</p>\n</li>\n<li><p>b</p>\n</li>\n</ol>\n"
    );
    assert_eq!(
        markdown("- [x] a\n- [ ] b"),
        "<ul class=\"tight\">\n<li class=\"done\"><p>a</p>\n</li>\n<li class=\"open\"><p>b</p>\n</li>\n</ul>\n"
    );
    assert!(markdown("- a\n\n- b").starts_with("<ul>"));
}

#[test]
fn quotes_and_rules() {
    assert_eq!(markdown("> a\n\n---"), "<blockquote><p>a</p>\n</blockquote>\n<hr>\n");
}

#[test]
fn tables() {
    let row = |cells: &[&str]| TableRow { line: 0, cells: cells.iter().map(|c| Rich::plain(*c)).collect() };
    let table = |rows| only(Content::Table { columns: vec![Align::Left, Align::Right], rows });
    let html = table(vec![row(&["a", "b"]), row(&["1"])]).replace('\n', "");
    assert_eq!(
        html,
        "<table><thead><tr><th class=\"left\" style=\"min-width:2ch\">a</th>\
         <th class=\"right\" style=\"min-width:2ch\">b</th></tr></thead>\
         <tbody><tr><td class=\"left\">1</td></tr></tbody></table>"
    );
    assert_eq!(table(Vec::new()), "<table>\n</table>\n");
}

/// 短い列は折らない。列が多ければ、紙に収まるほうを取る。
#[test]
fn a_short_column_keeps_its_width() {
    let widths = |columns: usize, cell: &str| {
        let rows = vec![
            TableRow { line: 0, cells: vec![Rich::plain("a"); columns] },
            TableRow { line: 1, cells: vec![Rich::plain(cell); columns] },
        ];
        let html = only(Content::Table { columns: vec![Align::Left; columns], rows });
        let found = html.split("min-width:").skip(1).map(|rest| rest[..rest.find("ch").expect("ch")].parse());
        found.collect::<Result<Vec<usize>, _>>().expect("numbers")
    };
    assert_eq!(widths(2, "文字列"), [7, 7]);
    assert_eq!(widths(1, "COMMAND"), [11]);
    assert_eq!(widths(1, &"x".repeat(99)), [constants::paper::COLUMN]);
    for columns in [3, 12, 60] {
        assert!(widths(columns, "internationalization").iter().sum::<usize>() <= constants::paper::COLUMNS);
    }
}

#[test]
fn code_keeps_its_colors() {
    let spans = vec![(0..2, Face::Keyword)];
    let html = only(Content::Code { language: "rust".into(), text: "fn a".into(), spans });
    assert_eq!(html, "<pre>\n<span style=\"color:#0000ffff;\">fn</span> a</pre>\n");
}

fn svg() -> Picture {
    Picture::read(b"<svg width='30' height='20'/>").expect("a picture")
}

#[test]
fn a_picture_is_written_into_the_page() {
    let html = only(Content::Picture(Arc::new(svg())));
    assert!(
        html.starts_with("<p><img width=\"30\" height=\"20\" src=\"data:image/svg+xml;base64,"),
        "{html}"
    );
}

#[test]
fn a_picture_that_cannot_be_shown_says_so() {
    let document = Document { blocks: vec![Block::new(0, Content::Picture(Arc::new(svg()))); 3] };
    let page = Page { title: "a", body: Body::Document(&document), tab_width: 4, usage: Usage::Pdf(&A4) };
    assert_eq!(html(&page, &|_| None).matches("Cannot read a picture").count(), 3);
    // 2 枚で上限を超える
    let half = |_: &Picture| Some(vec![0; MAX_PICTURES_BYTES / 2 + 1]);
    let html = html(&page, &half);
    assert_eq!((html.matches("<img").count(), html.matches("Too many pictures").count()), (1, 2));
    assert_eq!(only(Content::Notice("<a>".into())), "<p class=\"notice\">&lt;a&gt;</p>\n");
}

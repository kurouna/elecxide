use std::time::{Duration, Instant};

use constants::preview::MAX_DEPTH;
use document::{Align, Block, Content, Document, Form, Item, LineKind, Rich, Sheet, TableRow, typeset};
use proptest::prelude::*;
use style::Face;

fn p(text: &str) -> Block {
    Block::new(0, Content::Paragraph(Rich::plain(text)))
}

fn set(blocks: Vec<Block>) -> Sheet {
    typeset(&Document { blocks })
}

fn list(first: Option<u64>, is_loose: bool, items: Vec<Vec<Block>>) -> Block {
    let items = items.into_iter().map(|blocks| Item { line: 0, check: None, blocks }).collect();
    Block::new(0, Content::List { first, is_loose, items })
}

/// 下げる桁の分だけ空けて見せたもの。
fn shown(sheet: &Sheet) -> Vec<String> {
    let line = |(text, look): (&str, &document::LineLook)| {
        let mark = text::display_width(&text[..look.mark], 1);
        let mut row = vec![' '; look.indent - mark];
        look.bars.iter().filter(|at| **at < look.indent - mark).for_each(|at| row[*at] = '│');
        row.into_iter().chain(text.chars()).collect()
    };
    sheet.text.split('\n').zip(&sheet.form.looks).map(line).collect()
}

#[test]
fn blocks_are_separated_by_a_blank_line() {
    let heading = Block {
        line: 0,
        ids: vec!["a".into(), "b".into()],
        content: Content::Heading { level: 1, text: Rich::plain("A") },
    };
    let sheet = set(vec![heading, p("one\ntwo"), Block::new(9, Content::Rule)]);
    assert_eq!(shown(&sheet), ["A", "", "one", "two", "", ""]);
    assert!(sheet.form.looks[0].size > 1. && sheet.form.looks[0].is_underlined);
    assert_eq!(sheet.form.looks[5].kind, LineKind::Rule);
    assert_eq!(
        (sheet.spans, sheet.form.anchors),
        (vec![(0..1, Face::Heading)], vec![("a".to_owned(), 0), ("b".to_owned(), 0)])
    );
}

#[test]
fn an_empty_document_is_one_empty_line() {
    let sheet = set(vec![]);
    assert_eq!((sheet.text.as_str(), sheet.form.looks.len()), ("", 1));
}

#[test]
fn items_hang_from_their_marks() {
    let inner = list(None, false, vec![vec![p("x")]]);
    let sheet = set(vec![list(None, false, vec![vec![p("a\nb"), inner], vec![p("c")]])]);
    assert_eq!(shown(&sheet), ["• a", "   b", "    ◦ x", "• c"]);
    assert_eq!(
        sheet.form.looks.iter().map(|l| (l.indent, l.mark)).collect::<Vec<_>>(),
        [(3, 4), (3, 0), (6, 4), (3, 4)]
    );
}

#[test]
fn numbers_are_lined_up() {
    let items = (0..3).map(|_| vec![p("a")]).collect();
    assert_eq!(shown(&set(vec![list(Some(9), false, items)])), [" 9. a", "10. a", "11. a"]);
}

#[test]
fn loose_items_are_apart_and_empty_ones_keep_their_mark() {
    let sheet = set(vec![list(None, true, vec![vec![p("a"), p("b")], vec![]])]);
    assert_eq!(shown(&sheet), ["• a", "   ", "   b", "", "• "]);
    let code = Block::new(
        0,
        Content::Code { language: "js".into(), text: "x\n\ny".into(), spans: vec![(3..4, Face::Keyword)] },
    );
    let sheet = set(vec![list(None, false, vec![vec![code]])]);
    assert_eq!(shown(&sheet), ["• ", "   x", "   ", "   y"], "コードは印の次の行から");
    assert_eq!((sheet.form.codes[0].language.as_str(), sheet.form.codes[0].lines.clone()), ("js", 1..4));
    assert_eq!(&sheet.text[sheet.spans.last().expect("span").0.clone()], "y");
}

#[test]
fn checks_are_drawn_as_marks() {
    let item = |check| Item { line: 0, check: Some(check), blocks: vec![p("a")] };
    let list = Content::List { first: None, is_loose: false, items: vec![item(true), item(false)] };
    assert_eq!(set(vec![Block::new(0, list)]).text, "☑ a\n☐ a");
}

#[test]
fn quotes_have_a_bar_for_each_depth() {
    let inner = Block::new(0, Content::Quote(vec![p("b")]));
    let sheet = set(vec![Block::new(0, Content::Quote(vec![p("a"), inner])), p("c")]);
    assert_eq!(shown(&sheet), ["│ a", "│ ", "│ │ b", "", "c"]);
}

#[test]
fn cells_are_put_on_one_line() {
    let row = |cells: &[&str]| TableRow { line: 0, cells: cells.iter().map(|c| Rich::plain(*c)).collect() };
    let table = Content::Table {
        columns: vec![Align::Left, Align::Right],
        rows: vec![row(&["名前", "b"]), row(&["1", "2\n3\t4"]), row(&["only"])],
    };
    let sheet = set(vec![Block::new(0, table)]);
    assert_eq!(sheet.text, "名前\tb\n1\t2 3 4\nonly", "足りない欄は補わない");
    let widths: Vec<_> = sheet.form.tables[0].columns.iter().map(|c| c.width).collect();
    assert_eq!(widths, [4, 5]);
    assert!(sheet.form.looks.iter().all(|l| l.kind == LineKind::Row(0)));
    assert_eq!(sheet.spans, [(0..8, Face::Strong)], "見出しの段");
}

/// 仕事の量は、書かれたものの長さに比例する。行と飾りの数を掛けると、裏の仕事が何分も終わらない。
#[test]
fn long_code_and_wide_tables_are_set_in_time() {
    let start = Instant::now();
    let count = 100_000;
    let spans: Vec<_> = (0..count).map(|n| (n * 2..n * 2 + 1, Face::Keyword)).collect();
    let text = "a\n".repeat(count);
    let code = Content::Code { language: String::new(), text: text.clone(), spans: spans.clone() };
    assert_eq!(set(vec![Block::new(0, code)]).spans, spans);
    let links = spans.iter().map(|(at, _)| (at.clone(), "x".into())).collect();
    let rich = Rich { text, spans, links };
    assert_eq!(set(vec![Block::new(0, Content::Paragraph(rich))]).form.links.len(), count);

    let row = |count: usize| TableRow { line: 0, cells: vec![Rich::plain("a"); count] };
    let rows = [vec![row(20_000)], vec![row(1); 20_000]].concat();
    let sheet = set(vec![Block::new(0, Content::Table { columns: vec![Align::Left; 20_000], rows })]);
    assert_eq!(sheet.form.looks.len(), 20_001);
    assert!(sheet.text.len() < 100_000);
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}

/// 何行にも掛かる飾りは、行ごとに分かれ、重なる順は変わらない。
#[test]
fn marks_over_many_lines_are_divided() {
    let rich = Rich {
        text: "ab\n\ncd\n漢".into(),
        spans: vec![(1..10, Face::Strong), (4..5, Face::Code), (2..4, Face::Link), (7..10, Face::Link)],
        links: vec![(1..5, "x".into())],
    };
    let sheet = set(vec![p("0"), Block::new(0, Content::Paragraph(rich))]);
    let seen: Vec<_> = sheet.spans.iter().map(|(at, face)| (&sheet.text[at.clone()], *face)).collect();
    let strong = Face::Strong;
    let expected = [("b", strong), ("cd", strong), ("c", Face::Code), ("漢", strong), ("漢", Face::Link)];
    assert_eq!(seen, expected);
    let links: Vec<_> = sheet.form.links.iter().map(|(at, _)| &sheet.text[at.clone()]).collect();
    assert_eq!(links, ["b", "c"]);
}

/// 深さは、文書を作る側が `MAX_DEPTH` で抑える約束。そこまでなら、狭いスタックでもたどれる。
#[test]
fn a_document_as_deep_as_allowed_needs_little_stack() {
    let work = || {
        let nested = (0..MAX_DEPTH).fold(p("x"), |inner, n| match n % 2 {
            0 => Block::new(0, Content::Quote(vec![inner])),
            _ => list(None, false, vec![vec![inner]]),
        });
        let mut document = Document { blocks: vec![nested] };
        let mut count = 0;
        document.each_block(&mut |_| count += 1);
        (count, typeset(&document.clone()).text)
    };
    let done = std::thread::Builder::new().stack_size(256 * 1024).spawn(work).expect("thread").join();
    let (count, text) = done.expect("a sheet");
    assert_eq!(count, MAX_DEPTH + 1);
    assert!(text.ends_with('x'), "{text}");
}

/// 1 行の終わりと次の行の始まりは、同じ所ではない。
#[test]
fn links_are_found_from_a_place() {
    let link = |at: std::ops::Range<usize>| (at, String::new());
    let form = Form { links: vec![link(2..4), link(4..6), link(9..10)], ..Form::default() };
    let starts = |at| form.links_from(at).iter().map(|(range, _)| range.start).collect::<Vec<_>>();
    assert_eq!([starts(0), starts(3)], [[2, 4, 9], [2, 4, 9]]);
    assert_eq!((starts(4), starts(6), starts(10)), (vec![4, 9], vec![9], vec![]));
    assert_eq!(Form::default().links_from(3), []);
}

/// 元の本文と一緒に送るための、行の対応。
#[test]
fn a_source_line_lies_between_two_shown_lines() {
    let form = Form { sources: vec![(1, 2), (3, 6), (4, 7)], ..Form::default() };
    for (source, expected) in [
        (-1., (0, 0, 0.)),
        (0., (0, 0, 0.)),
        (1.9, (0, 0, 0.)),
        (2., (1, 3, 0.)),
        (3., (1, 3, 0.25)),
        (6., (3, 4, 0.)),
        (6.5, (3, 4, 0.5)),
        (7., (4, 4, 0.)),
        (100.5, (4, 4, 0.)),
    ] {
        assert_eq!(form.around(source), expected, "{source}");
    }
    let plain = Form::default();
    assert_eq!((plain.around(3.25), plain.around(-2.)), ((3, 4, 0.25), (0, 1, 0.)), "元と同じ行");
}

#[test]
fn the_source_lines_never_go_back() {
    let at = |line, text: &str| Block { line, ..p(text) };
    let sheet = set(vec![at(0, "a"), at(4, "b"), at(2, "note"), at(6, "c")]);
    assert_eq!(sheet.form.sources, [(0, 0), (2, 4), (6, 6)]);
    // 1 行に詰めて書いたものは、その行の始まりが、最初のものに当たる
    let sheet = set(vec![at(0, "a"), at(0, "b"), at(3, "c"), at(3, "d")]);
    assert_eq!(sheet.form.sources, [(0, 0), (4, 3)]);
    assert_eq!((sheet.form.around(0.), sheet.form.around(3.)), ((0, 4, 0.), (4, 4, 0.)));
}

fn block() -> impl Strategy<Value = Block> {
    let text = "[ab漢\n]{0,8}";
    let rich = text.prop_map(|t: String| {
        let whole = 0..t.len();
        Rich { spans: vec![(whole.clone(), Face::Strong)], links: vec![(whole, "x".into())], text: t }
    });
    let leaf = prop_oneof![
        rich.clone().prop_map(Content::Paragraph),
        (1..7usize, rich).prop_map(|(level, text)| Content::Heading { level, text }),
        text.prop_map(|text| Content::Code { language: String::new(), text, spans: Vec::new() }),
        Just(Content::Rule),
    ];
    let content = leaf.prop_recursive(3, 24, 4, |inner| {
        let blocks = prop::collection::vec(inner.prop_map(|c| Block::new(0, c)), 0..4);
        let items = prop::collection::vec(blocks.clone(), 0..4);
        prop_oneof![
            blocks.prop_map(Content::Quote),
            (items, any::<bool>(), prop::option::of(0..200u64)).prop_map(|(items, is_loose, first)| {
                let items = items.into_iter().map(|blocks| Item { line: 0, check: None, blocks }).collect();
                Content::List { first, is_loose, items }
            }),
        ]
    });
    content.prop_map(|c| Block::new(0, c))
}

proptest! {
    /// どんな木でも、行と組み方の数は合い、飾りは本文の中に収まる。
    #[test]
    fn a_sheet_is_always_consistent(blocks in prop::collection::vec(block(), 0..5)) {
        let sheet = set(blocks);
        let lines: Vec<_> = sheet.text.split('\n').collect();
        prop_assert_eq!(lines.len(), sheet.form.looks.len());
        for (at, _) in &sheet.spans {
            prop_assert!(!sheet.text[at.clone()].contains('\n'));
        }
        for (at, _) in &sheet.form.links {
            prop_assert!(!sheet.text[at.clone()].contains('\n'));
        }
        prop_assert!(sheet.form.links.is_sorted_by_key(|(at, _)| at.start));
        for (n, code) in sheet.form.codes.iter().enumerate() {
            prop_assert!(!code.lines.is_empty(), "空のコードにも、写すボタンを置く行がある");
            prop_assert!(sheet.form.looks[code.lines.clone()].iter().all(|l| l.kind == LineKind::Code(n)));
        }
        prop_assert!(sheet.form.looks.iter().all(|l| l.bars.iter().all(|bar| *bar < l.indent)));
    }
}

//! 編集の途中や、わざと崩した文書でも、短い時間で、溢れずに読める。

use std::time::{Duration, Instant};

use constants::preview::{MAX_BYTES, MAX_DEPTH};
use document::{Content, Rich, typeset};
use proptest::prelude::*;

use super::{depth, each_rich, read, shape};

/// 大きさに比例していれば、最適化しない組み立てでも届かない。2 乗なら、はるかに超える。
const ENOUGH: Duration = Duration::from_secs(30);

fn is_read_quickly(name: &str, source: String) {
    let begun = Instant::now();
    drop(html::parse(source));
    let took = begun.elapsed();
    println!("{took:>10.1?} {name}");
    assert!(took < ENOUGH, "{name}: {took:?}");
}

/// 上限の大きさでも終わる。
#[test]
fn the_largest_documents_are_read() {
    for part in ["<", "&", "<script>", "<div>", "<x a=\"", "<p>a"] {
        is_read_quickly(part, part.repeat(MAX_BYTES / part.len()));
    }
    // 付ける相手の無い名前が、項目をまたいで溜まる
    let part = "<li><a id=x></a>";
    is_read_quickly("names in items", format!("<ul>{}", part.repeat(MAX_BYTES / part.len() - 1)));
}

#[test]
fn hostile_documents_take_time_in_proportion() {
    const SIZE: usize = MAX_BYTES / 8;
    let long = format!("<a href=\"{}\">", "x".repeat(SIZE / 2));
    let sources = [
        // 印だけ
        "<",
        "&",
        "<!",
        "<!--",
        "</",
        ">",
        "\"",
        "&#",
        "&amp",
        " ",
        "\n",
        "a ",
        "日\n",
        // 閉じないもの
        "<script>",
        "<style>",
        "<div>",
        "<p>",
        "<li>",
        "<b>",
        "<b>a",
        "<kbd>a",
        "<span>",
        "<a href=x>a",
        "<h1>a",
        "<ul>",
        "<ul><li>",
        "<blockquote>",
        "<table>",
        "<table><tr><td>",
        "<table><tr><td>a",
        "<tr>",
        "<td>",
        "<dl><dt>a<dd>",
        "<pre>",
        "<pre>a",
        "<button>",
        "<select><option>a",
        "<template>",
        "<svg>",
        "<svg><p>",
        "<div hidden>",
        "<x>",
        "<x a=\"",
        "<x a='",
        "<x a=b ",
        "<ruby>a<rt>b",
        "<q>",
        "<a id=x>",
        "<p id=x>a",
        // 相手の無い終わりと、空のもの
        "</div>",
        "</b>",
        "</p>",
        "</li>",
        "</table>",
        "<br>",
        "<hr>",
        "<img src=a>",
        "<script></script>",
        "<!-- -->",
        "<b>a</b> ",
        "<b><p>a</b>",
        "<p>a</p>\n",
        "<input type=checkbox>",
        // 名前だけが溜まるもの
        "<blockquote><div id=x></div></blockquote>",
        "<blockquote id=x><a id=y></a></blockquote>",
        "<li><a id=x></a>",
        "<table id=x></table>",
        "<table id=x><td>a</table>",
        // 図と数式
        "<svg/>",
        "<svg><svg>",
        "<svg></svg>",
        "<svg><foreignObject>",
        "<svg><foreignObject><p>a",
        "<math>",
        "<math><mtext>",
        "<math><kbd/>",
        "<math><mi>a</mi></math>",
        "<math><![CDATA[a]]>",
        "<![CDATA[",
        "<xmp>",
        "<table><td colspan=9 rowspan=9>a",
        "<ul><li></li></ul>",
    ];
    let mut cases: Vec<_> =
        sources.iter().map(|part| ((*part).to_owned(), part.repeat(SIZE / part.len()))).collect();
    // 開いたままのものの下で、同じことを繰り返す
    for (open, part) in [
        ("<div>", "<p>"),
        ("<div>", "</b>"),
        ("<div>", "</p>"),
        ("<x>", "</y>"),
        ("<b>", "<p>a"),
        ("<ul>", "</li>"),
        ("<table>", "<tr>"),
        ("<div>", "<li>"),
        ("<table><tr><td>", "</table>"),
        ("<div>", "</div>"),
        ("<svg><g>", "</a>"),
        ("<svg>", "</svg>"),
        ("<math><mtext>", "</math>"),
        ("<a id=x>", "<blockquote></blockquote>"),
        ("<a id=x>", "<blockquote id=y><a id=z></a></blockquote>"),
    ] {
        let half = |part: &str| part.repeat(SIZE / 2 / part.len());
        cases.push((format!("{open}…{part}"), half(open) + &half(part)));
    }
    cases.push(("a long link".into(), long.clone() + &"<p>a".repeat(SIZE / 8)));
    cases.push((
        "a long link in cells".into(),
        format!("{long}<table>{}", "<tr><td>a<td>b".repeat(SIZE / 28)),
    ));
    cases.push(("attributes".into(), format!("<x {}>", "a=b ".repeat(SIZE / 4 - 2))));
    for (name, source) in cases {
        is_read_quickly(&name, source);
    }
}

/// 中の文字を見せる要素。
const SHOWN: [&str; 46] = [
    "p",
    "div",
    "b",
    "i",
    "code",
    "kbd",
    "a href=x",
    "a name=y",
    "a id='' name=y",
    "h1",
    "h2",
    "ul",
    "ol start=2",
    "li",
    "dl",
    "dt",
    "dd",
    "blockquote",
    "pre",
    "table",
    "table id=t",
    "tr",
    "td",
    "th",
    "thead",
    "tbody",
    "caption",
    "button",
    "option",
    "span",
    "summary",
    "ruby",
    "rt",
    "q",
    "x-y",
    "p id=a",
    "ul id=b",
    "td colspan=2 rowspan=2",
    "td colspan=3 rowspan=0",
    "td rowspan=3",
    "br",
    "hr",
    "math",
    "mtext",
    "mi",
    "font size=2",
];

const DRAWN: [&str; 6] = ["svg", "svg", "foreignObject", "desc", "g", "annotation"];

fn part_of(names: Vec<&'static str>) -> impl Strategy<Value = String> {
    let names = prop::sample::select(names);
    let end = |name: &str| format!("</{}>", name.split(' ').next().unwrap_or_default());
    prop_oneof![
        6 => names.clone().prop_map(|name| format!("<{name}>")),
        4 => names.clone().prop_map(end),
        1 => names.clone().prop_map(|name| format!("<{name} />")),
        // 中身の無いもの
        1 => names.prop_map(move |name| format!("<{name}>{}", end(name))),
        1 => prop::sample::select(vec![" ", "\n", "<!--\n <p>\n-->", "<![CDATA[\n]]>", "<input type=checkbox>"])
            .prop_map(str::to_owned),
    ]
}

fn part() -> impl Strategy<Value = String> {
    part_of(SHOWN.to_vec())
}

fn part_or_drawing() -> impl Strategy<Value = String> {
    part_of([&SHOWN[..], &DRAWN].concat())
}

/// どの要素も、開いた順の逆に閉じてある文書。
fn balanced() -> impl Strategy<Value = String> {
    let leaf = prop::sample::select(vec![
        "x",
        " ",
        "<br>",
        "<!-- <p> -->",
        "<math><kbd/><td/><q/>x</math>",
        "<svg><svg/><g/></svg>",
        "<td/>",
        "",
    ]);
    // HTML では閉じない `/>` は、閉じるものと組にする
    let leaf = leaf.prop_map(|leaf| if leaf == "<td/>" { "<td/></td>".to_owned() } else { leaf.to_owned() });
    leaf.prop_recursive(6, 40, 4, |inner| {
        let names: Vec<_> =
            [&SHOWN[..], &DRAWN].concat().into_iter().filter(|name| !["br", "hr"].contains(name)).collect();
        (prop::sample::select(names), prop::collection::vec(inner, 0..4)).prop_map(|(name, children)| {
            format!("<{name}>{}</{}>", children.concat(), name.split(' ').next().unwrap_or_default())
        })
    })
}

/// 段落とコードの、行と文字。
fn each_line(source: &str, visit: &mut dyn FnMut(usize, &str)) {
    read(source).each_block(&mut |block| match &block.content {
        Content::Heading { text, .. } | Content::Paragraph(text) => visit(block.line, &text.text),
        Content::Code { text, .. } => visit(block.line, text),
        _ => {}
    });
}

proptest! {
    /// どんな文字でも読めて、並べられる。
    #[test]
    fn anything_can_be_read(source in "[a-c \n<>/!\"'=&#;?漢\u{3000}-]{0,80}") {
        for open in ["", "<", "<!--", "<p ", "<script>", "<table><tr><td>", "<svg>", "<pre>"] {
            let _ = typeset(&read(&format!("{open}{source}")));
        }
    }

    /// タグがどう崩れていても、見せる文字は 1 つも消えず、増えない。リンクは重ならない。
    #[test]
    fn no_word_is_lost(parts in prop::collection::vec(part(), 0..60)) {
        let mut source = String::new();
        for (i, part) in parts.iter().enumerate() {
            source += &format!("{part}{i}w");
        }
        let document = read(&source);
        let mut words = Vec::new();
        each_rich(&document.blocks, &mut |text| {
            let digits = text.text.split(|c: char| !c.is_ascii_digit() && c != 'w');
            words.extend(digits.flat_map(|t| t.split_inclusive('w')).filter(|w| w.ends_with('w')).map(str::to_owned));
            let mut end = 0;
            for (at, _) in &text.links {
                assert!(end <= at.start && at.start < at.end && at.end <= text.text.len(), "{text:?}");
                end = at.end;
            }
            assert!(text.spans.iter().all(|(at, _)| text.text.get(at.clone()).is_some_and(|t| !t.is_empty())));
        });
        words.sort_by_key(|w| w[..w.len() - 1].parse::<usize>().ok());
        let expected: Vec<_> = (0..parts.len()).map(|i| format!("{i}w")).collect();
        prop_assert_eq!(words, expected, "{}", source);
        let _ = typeset(&document);
    }

    /// 打っている途中のどこで切っても読める。
    #[test]
    fn a_page_can_be_cut_anywhere(at in 0usize..400) {
        let page = "<h1 id=\"a\">題</h1>\n<p>文 <a href='x'>リンク</a><img src=\"a.png\"></p>\n<ul><li>一<li>二</ul>\n\
                    <table><tr><th>a<th>b<tr><td>1<td>2</table>\n<!-- 注 --><script>x</script><pre>\ncode</pre>";
        let at = (0..=at.min(page.len())).rev().find(|at| page.is_char_boundary(*at)).unwrap_or(0);
        // 名前がまだ無ければ、タグかどうかは決まらない
        let found = shape(page[..at].trim_end_matches('/').trim_end_matches('<'));
        prop_assert!(at < 20 || found.starts_with("h1("), "{}", found);
        prop_assert!(!found.contains('<'), "{}", found);
    }

    /// 閉じた要素は、後ろに何も残さない。
    #[test]
    fn a_closed_element_leaves_nothing(page in prop::collection::vec(balanced(), 0..4)) {
        let page = page.concat();
        let found = read(&format!("{page}<p>end</p>"));
        let last = found.blocks.last().map(|block| block.content.clone());
        prop_assert_eq!(last, Some(Content::Paragraph(Rich::plain("end"))), "{}", page);
    }

    /// どの段落の行も、最初の文字か、その前の要素の行。
    #[test]
    fn a_paragraph_begins_where_it_is_written(parts in prop::collection::vec(part_or_drawing(), 0..40)) {
        let (mut source, mut places) = (String::new(), Vec::new());
        for (i, part) in parts.iter().enumerate() {
            let begun = source.matches('\n').count();
            source += &format!("{part}\n{i}w\n");
            places.push(begun..source.matches('\n').count());
        }
        each_line(&source, &mut |line, text| {
            let word = text.split(|c: char| !c.is_ascii_digit() && c != 'w').find(|w| w.ends_with('w'));
            let Some(at) = word.and_then(|w| places.get(w[..w.len() - 1].parse::<usize>().ok()?)) else { return };
            assert!(at.contains(&line), "{line} {at:?} {text:?} {source:?}");
        });
    }

    /// 行は減らない。
    #[test]
    fn lines_only_go_forward(parts in prop::collection::vec(part_or_drawing(), 0..40)) {
        let source: String = parts.iter().map(|part| format!("{part}x\n")).collect();
        let sheet = typeset(&read(&source));
        prop_assert!(sheet.form.sources.is_sorted());
        prop_assert!(sheet.form.sources.iter().all(|(_, line)| *line <= source.matches('\n').count()));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(40))]

    /// 何をいくら繰り返しても、すぐ読めて、木は深くならない。
    #[test]
    fn repeating_anything_is_harmless(parts in prop::collection::vec(part_or_drawing(), 1..8)) {
        const SIZE: usize = 128 * 1024;
        let unit = parts.concat();
        let source = unit.repeat(SIZE / unit.len());
        let begun = Instant::now();
        let document = read(&source);
        let _ = typeset(&document);
        prop_assert!(begun.elapsed() < ENOUGH, "{}: {:?}", unit, begun.elapsed());
        prop_assert!(depth(&document.blocks) <= MAX_DEPTH + 2, "{}: {}", unit, depth(&document.blocks));
    }
}

//! 元: elecxzy `src/components/previews/HtmlPreview.dom.test.ts`、`previewSanitize.dom.test.ts` の、CSS と無害化によらない項目。

mod anything;
mod blocks;
mod foreign;
mod hidden;
mod inline;
mod lines;
mod tables;
mod tokens;

use document::{Block, Content, Document, Rich};
use html::parse;

fn read(source: &str) -> Document {
    parse(source.to_owned())
}

/// 木を 1 行に書いたもの。中身は `(` と `)` で囲み、名前は `#` に続ける。
fn shape(source: &str) -> String {
    all(&read(source).blocks)
}

fn all(blocks: &[Block]) -> String {
    blocks.iter().map(shape_of).collect::<Vec<_>>().join(" ")
}

fn shape_of(block: &Block) -> String {
    let ids: String = block.ids.iter().map(|id| format!("#{id}")).collect();
    let content = match &block.content {
        Content::Heading { level, text } => format!("h{level}({})", text.text),
        Content::Paragraph(text) => format!("p({})", text.text),
        Content::Code { language, text, .. } => format!("code:{language}({text})"),
        Content::Quote(blocks) => format!("quote({})", all(blocks)),
        Content::List { first, is_loose, items } => {
            let mark = |check| match check {
                None => "",
                Some(true) => "[x]",
                Some(false) => "[ ]",
            };
            let items: Vec<_> =
                items.iter().map(|i| format!("li({}{})", mark(i.check), all(&i.blocks))).collect();
            let name = first.map_or("ul".into(), |n| format!("ol{n}"));
            format!("{name}{}({})", if *is_loose { "~" } else { "" }, items.join(" "))
        }
        Content::Table { rows, .. } => {
            let row = |cells: &[Rich]| cells.iter().map(|c| c.text.clone()).collect::<Vec<_>>().join("|");
            let rows: Vec<_> = rows.iter().map(|r| row(&r.cells)).collect();
            format!("table({})", rows.join("/"))
        }
        Content::Figure { images, text } => format!("img({}={})", text.text, images.join(",")),
        Content::Rule => "hr".into(),
        Content::Picture(_) | Content::Notice(_) | Content::Group(_) => unreachable!("読み手は作らない"),
    };
    content + &ids
}

fn assert_shapes(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        assert_eq!(shape(source), *expected, "{source:?}");
    }
}

/// ただ 1 つの段落。
fn paragraph(source: &str) -> Rich {
    match &read(source).blocks[..] {
        [Block { content: Content::Paragraph(text), .. }] => text.clone(),
        other => panic!("{other:?}"),
    }
}

/// どの深さの文字も、前から順に。
fn each_rich(blocks: &[Block], visit: &mut dyn FnMut(&Rich)) {
    for block in blocks {
        match &block.content {
            Content::Heading { text, .. } | Content::Paragraph(text) | Content::Figure { text, .. } => {
                visit(text);
            }
            Content::Code { text, .. } => visit(&Rich::plain(text.clone())),
            Content::Quote(blocks) => each_rich(blocks, visit),
            Content::List { items, .. } => items.iter().for_each(|i| each_rich(&i.blocks, visit)),
            Content::Table { rows, .. } => rows.iter().flat_map(|r| &r.cells).for_each(&mut *visit),
            _ => {}
        }
    }
}

/// 木の深さ。
fn depth(blocks: &[Block]) -> usize {
    let inner = |block: &Block| match &block.content {
        Content::Quote(blocks) => depth(blocks),
        Content::List { items, .. } => items.iter().map(|item| depth(&item.blocks)).max().unwrap_or(0),
        _ => 0,
    };
    blocks.iter().map(|block| 1 + inner(block)).max().unwrap_or(0)
}

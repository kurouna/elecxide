//! 元: elecxzy `src/utils/markdownPreviewHtml.test.ts`、`previewLinks.test.ts`。

mod blocks;
mod hostile;
mod inline;
mod lines;

use document::{Block, Content, Document, Rich};
use markdown::parse;

fn read(source: &str) -> Document {
    parse(source.to_owned())
}

/// 木を 1 行に書いたもの。中身は `(` と `)` で囲む。
fn shape(source: &str) -> String {
    let blocks: Vec<_> = read(source).blocks.iter().map(shape_of).collect();
    blocks.join(" ")
}

fn all(blocks: &[Block]) -> String {
    blocks.iter().map(shape_of).collect::<Vec<_>>().join(" ")
}

fn shape_of(block: &Block) -> String {
    match &block.content {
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
    }
}

/// ただ 1 つの段落。
fn paragraph(source: &str) -> Rich {
    match &read(source).blocks[..] {
        [Block { content: Content::Paragraph(text), .. }] => text.clone(),
        other => panic!("{other:?}"),
    }
}

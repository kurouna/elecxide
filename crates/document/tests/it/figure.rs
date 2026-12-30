//! 文書の外の画像を、絵に差し替える。

use std::cell::RefCell;
use std::sync::Arc;

use document::{Block, Content, Document, Fetch, Figure, Figures, Picture, Rich, Unseen};

/// `幅.png` を読む。読んだものを覚える。
#[derive(Default)]
struct Shelf(RefCell<Vec<String>>);

impl Fetch for Shelf {
    fn fetch(&self, source: &str, known: Option<&Figure>) -> Figure {
        self.0.borrow_mut().push(format!("{source}{}", if known.is_some() { " again" } else { "" }));
        let picture = |width: &str| {
            let svg = format!("<svg width='{width}' height='1'/>");
            Picture::read(svg.as_bytes()).map(Arc::new).ok_or_else(|| Unseen::Broken(format!("bad {source}")))
        };
        let shown = source.strip_suffix(".png").map_or(Err(Unseen::Elsewhere), picture);
        Figure { file: None, shown }
    }
}

fn figure(images: &[&str], link: &str) -> Document {
    let text = Rich { links: vec![(0..1, link.into())], ..Rich::plain("text") };
    let images = images.iter().map(|s| (*s).to_owned()).collect();
    Document { blocks: vec![Block::new(3, Content::Figure { images, text })] }
}

fn seen(content: &Content) -> String {
    match content {
        Content::Picture(picture) => format!("[{}]", picture.width),
        Content::Notice(reason) => format!("!{reason}"),
        Content::Paragraph(text) | Content::Figure { text, .. } => text.text.clone(),
        Content::Group(blocks) => {
            assert!(blocks.iter().all(|b| b.line == 3), "元の行に付いて行く");
            blocks.iter().map(|b| seen(&b.content)).collect::<Vec<_>>().join(" ")
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_picture_takes_the_place_of_its_words() {
    for (images, link, expected) in [
        (&["7.png"][..], "7.png", "[7]"),
        (&["7.png", "8.png"], "8.png", "[7] [8]"),
        // 読みに行かないものは、代わりの文字のまま
        (&["https://a"], "https://a", "text"),
        (&["7.png", "https://a"], "7.png", "[7] text"),
        (&["x.png"], "x.png", "!bad x.png text"),
        // 画像に付いたリンクは、下に残す
        (&["7.png"], "https://b", "[7] text"),
    ] {
        let mut document = figure(images, link);
        let _ = Figures::default().placed(&mut document, &Shelf::default());
        assert_eq!(seen(&document.blocks[0].content), expected, "{images:?}");
    }
}

#[test]
fn what_was_read_is_handed_back() {
    let shelf = Shelf::default();
    let mut twice = figure(&["7.png", "7.png"], "7.png");
    let known = Figures::default().placed(&mut twice, &shelf);
    let _ = known.placed(&mut figure(&["7.png"], "7.png"), &shelf);
    assert_eq!(*shelf.0.borrow(), ["7.png", "7.png again"], "同じ画像は 1 度だけ");
}

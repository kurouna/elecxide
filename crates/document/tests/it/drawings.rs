//! 画像と図の両方がある文書。

use std::cell::RefCell;
use std::sync::Arc;

use document::{
    Block, Content, Document, Draw, Drawings, Fault, Fetch, Figure, Ink, Picture, Rich, Sheet, Tools,
    illustrate, typeset_with_drawings,
};
use style::Color;

/// 描いたものと、読んだものを覚える。
#[derive(Default)]
struct Seen(RefCell<Vec<String>>);

fn picture(width: &str) -> Picture {
    Picture::read(format!("<svg width='{width}' height='1'/>").as_bytes()).expect("a picture")
}

impl Draw for Seen {
    fn knows(&self, language: &str) -> bool {
        language == "box"
    }

    fn draw(&self, _: &str, source: &str, _: &Ink) -> Result<Picture, Fault> {
        self.0.borrow_mut().push(format!("draw {source}"));
        Ok(picture(source))
    }
}

impl Fetch for Seen {
    fn fetch(&self, source: &str, known: Option<&Figure>) -> Figure {
        self.0.borrow_mut().push(format!("fetch {source}{}", if known.is_some() { " again" } else { "" }));
        known.cloned().unwrap_or_else(|| Figure { file: None, shown: Ok(Arc::new(picture(source))) })
    }
}

fn document(image: &str, diagram: &str) -> Document {
    let figure = Content::Figure { images: vec![image.into()], text: Rich::plain("words") };
    let code = Content::Code { language: "box".into(), text: diagram.into(), spans: Vec::new() };
    Document { blocks: vec![Block::new(0, figure), Block::new(1, code)] }
}

fn show(tools: &Seen, document: Document, known: &Drawings, is_stopped: bool) -> (Vec<Vec<f32>>, Drawings) {
    let (background, foreground) = (Color(0xffff_ffff), Color(0xff));
    let ink = Ink { background, foreground, is_dark: false, font: String::new(), size: 1. };
    let (mut widths, mut last) = (Vec::new(), None);
    let tools = Tools { draw: tools, fetch: tools };
    typeset_with_drawings(
        document,
        known,
        &ink,
        &tools,
        &|| is_stopped,
        &mut |sheet: Sheet, drawings, end| {
            assert!(last.is_none(), "最後の返事の後に、もう 1 つ来た");
            widths.push(sheet.form.pictures.iter().map(|(_, picture)| picture.width).collect());
            last = end.then_some(drawings);
        },
    );
    (widths, last.expect("a last reply"))
}

/// 画像はすぐに見せ、図は描けてから見せる。どちらも、変わるまで作り直さない。
#[test]
fn pictures_and_diagrams_are_kept_together() {
    let tools = Seen::default();
    let (widths, known) = show(&tools, document("7", "8"), &Drawings::default(), false);
    assert_eq!(widths, [vec![7.], vec![7., 8.]]);
    let (widths, known) = show(&tools, document("7", "8"), &known, false);
    assert_eq!(widths, [[7., 8.]]);
    let (widths, _) = show(&tools, document("7", "9"), &known, false);
    assert_eq!(widths, [[7., 8.], [7., 9.]], "描く間は、前の絵");
    assert_eq!(*tools.0.borrow(), ["fetch 7", "draw 8", "fetch 7 again", "fetch 7 again", "draw 9"]);
}

#[test]
fn a_stopped_reading_forgets_nothing() {
    let tools = Seen::default();
    let (_, known) = show(&tools, document("7", "8"), &Drawings::default(), false);
    let (widths, known) = show(&tools, document("7", "8"), &known, true);
    assert_eq!(widths, [[7., 8.]]);
    let (widths, _) = show(&tools, document("7", "8"), &known, false);
    assert_eq!(widths, [[7., 8.]], "もう 1 度は描かない");
}

/// 並べずに、木のまま絵を入れる。
#[test]
fn a_document_can_be_illustrated_as_it_is() {
    let seen = Seen::default();
    let ink = Ink {
        background: Color::WHITE,
        foreground: Color(0xff),
        is_dark: false,
        font: String::new(),
        size: 1.,
    };
    let mut document = document("2", "3");
    illustrate(&mut document, &ink, &Tools { draw: &seen, fetch: &seen }, &|| false);
    let widths: Vec<_> = document
        .blocks
        .iter()
        .map(|block| match &block.content {
            Content::Picture(picture) => picture.width,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!((widths, seen.0.into_inner()), (vec![2., 3.], vec!["fetch 2".to_owned(), "draw 3".into()]));
}

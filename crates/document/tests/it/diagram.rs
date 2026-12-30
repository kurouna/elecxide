//! 図の差し替え。元: elecxzy `src/utils/mermaid/{mermaidBlocks.dom,mermaidPlaceholder,mermaidCache}.test.ts`

use std::cell::{Cell, RefCell};

use document::{
    Block, Content, Diagrams, Document, Draw, Fault, Ink, Item, LineKind, Picture, Sheet,
    typeset_with_diagrams,
};
use style::Color;

/// `幅x高さ` を描く。描いたものを覚える。
#[derive(Default)]
struct Boxes(RefCell<Vec<String>>);

impl Draw for Boxes {
    fn knows(&self, language: &str) -> bool {
        language == "box"
    }

    fn draw(&self, _: &str, source: &str, ink: &Ink) -> Result<Picture, Fault> {
        self.0.borrow_mut().push(source.into());
        if source == "broken" {
            return Err(Fault::Engine("engine".into()));
        }
        let (width, height) = source.split_once('x').ok_or_else(|| Fault::Source(format!("bad {source}")))?;
        let size = ink.size;
        let svg = format!("<svg width='{width}' height='{height}' font-size='{size}'/>");
        Picture::read(svg.as_bytes()).ok_or_else(|| Fault::Source("size".into()))
    }
}

fn ink(size: f32) -> Ink {
    let (background, foreground) = (Color(0xffff_ffff), Color(0xff));
    Ink { background, foreground, is_dark: false, font: String::new(), size }
}

fn code(language: &str, text: &str) -> Block {
    Block::new(0, Content::Code { language: language.into(), text: text.into(), spans: Vec::new() })
}

fn boxes(sources: &[&str]) -> Document {
    Document { blocks: sources.iter().map(|text| code("box", text)).collect() }
}

/// 見せた順のもの。
fn show(engine: &Boxes, document: Document, known: &Diagrams, size: f32) -> (Vec<Sheet>, Diagrams) {
    let (mut sheets, mut last) = (Vec::new(), None);
    typeset_with_diagrams(document, known, &ink(size), engine, &|| false, &mut |sheet, diagrams, is_last| {
        assert!(last.is_none(), "最後の返事の後に、もう 1 つ来た");
        sheets.push(sheet);
        last = is_last.then_some(diagrams);
    });
    (sheets, last.expect("a last reply"))
}

/// 絵の幅、コード、断りを、出てくる順に。
fn seen(sheet: &Sheet) -> Vec<String> {
    let line = |(n, line): (usize, &str)| {
        if let Some((_, picture)) = sheet.form.pictures.iter().find(|(at, _)| *at == n) {
            return Some(format!("[{}]", picture.width));
        }
        let is_code = matches!(sheet.form.looks[n].kind, LineKind::Code(_));
        (!line.is_empty()).then(|| if is_code { format!("code {line}") } else { line.to_owned() })
    };
    sheet.text.split('\n').enumerate().filter_map(line).collect()
}

#[test]
fn code_is_shown_until_the_picture_is_drawn() {
    let engine = Boxes::default();
    let mut document = boxes(&["10x5"]);
    document.blocks[0].line = 7;
    document.blocks.extend([code("rust", "fn"), code("box", "  \n"), code("BOX", "20x5")]);
    let (sheets, known) = show(&engine, document.clone(), &Diagrams::default(), 1.);
    let shown: Vec<_> = sheets.iter().map(seen).collect();
    assert_eq!(shown[0], ["code 10x5", "code fn", "code   ", "code 20x5"]);
    assert_eq!(shown[1], ["[10]", "code fn", "code   ", "[20]"], "空のものは、書きかけのコード");
    assert_eq!(sheets[1].form.sources[0], (0, 7));
    // 変わっていなければ、描き直さず、待たせもしない
    let (sheets, _) = show(&engine, document, &known, 1.);
    assert_eq!((sheets.len(), engine.0.borrow().len()), (1, 2));
}

#[test]
fn only_what_changed_is_drawn_and_the_old_picture_stays_meanwhile() {
    let engine = Boxes::default();
    let (_, known) = show(&engine, boxes(&["1x1", "2x2", "1x1"]), &Diagrams::default(), 1.);
    assert_eq!(*engine.0.borrow(), ["1x1", "2x2"], "同じ図は 1 度だけ");
    engine.0.borrow_mut().clear();
    let (sheets, known) = show(&engine, boxes(&["1x1", "3x3", "1x1"]), &known, 1.);
    assert_eq!(sheets.iter().map(seen).collect::<Vec<_>>(), [["[1]", "[2]", "[1]"], ["[1]", "[3]", "[1]"]]);
    assert_eq!(*engine.0.borrow(), ["3x3"]);
    // 数が変われば、どれが前の絵か分からない
    let (sheets, _) = show(&engine, boxes(&["4x4", "1x1", "3x3", "1x1"]), &known, 1.);
    assert_eq!(seen(&sheets[0]), ["code 4x4", "[1]", "[3]", "[1]"]);
}

#[test]
fn a_mistake_keeps_the_last_picture_and_tells_why() {
    let engine = Boxes::default();
    let (sheets, first) = show(&engine, boxes(&["oops"]), &Diagrams::default(), 1.);
    assert_eq!(seen(&sheets[1]), ["bad oops", "code oops"], "前の絵が無ければ、コード");
    let (sheets, _) = show(&engine, boxes(&["oops"]), &first, 1.);
    assert_eq!((sheets.len(), engine.0.borrow().len()), (1, 1), "書いた人の誤りは、直すまで同じ");

    let (_, known) = show(&engine, boxes(&["5x5"]), &first, 1.);
    let (sheets, known) = show(&engine, boxes(&["5x"]), &known, 1.);
    assert_eq!(seen(&sheets[1]), ["size", "[5]"]);
    let (sheets, _) = show(&engine, boxes(&["5"]), &known, 1.);
    assert_eq!(
        [seen(&sheets[0]), seen(&sheets[1])],
        [vec!["[5]"], vec!["bad 5", "[5]"]],
        "誤りが続いても残る"
    );
}

#[test]
fn a_failure_of_the_engine_is_tried_again() {
    let engine = Boxes::default();
    let (_, known) = show(&engine, boxes(&["broken"]), &Diagrams::default(), 1.);
    let _ = show(&engine, boxes(&["broken"]), &known, 1.);
    assert_eq!(engine.0.borrow().len(), 2);
}

/// 止めるまでに描いたものと、前から描いてあったものは、どこで止めても残る。止めたせいで描けなかったものは、誤りにしない。
#[test]
fn stopping_keeps_what_was_drawn() {
    struct Stopped<'a>(&'a Boxes, &'a Cell<bool>);
    impl Draw for Stopped<'_> {
        fn knows(&self, language: &str) -> bool {
            self.0.knows(language)
        }
        fn draw(&self, language: &str, source: &str, ink: &Ink) -> Result<Picture, Fault> {
            self.1.set(self.1.get() || source == "3x3");
            if source == "3x3" {
                Err(Fault::Engine("stopped".into()))
            } else {
                self.0.draw(language, source, ink)
            }
        }
    }
    let engine = Boxes::default();
    let (_, known) = show(&engine, boxes(&["1x1", "5x5"]), &Diagrams::default(), 1.);
    engine.0.borrow_mut().clear();
    let is_stopped = Cell::new(false);
    let mut last = None;
    typeset_with_diagrams(
        boxes(&["2x2", "3x3", "4x4", "1x1", "5x5"]),
        &known,
        &ink(1.),
        &Stopped(&engine, &is_stopped),
        &|| is_stopped.get(),
        &mut |sheet, diagrams, _| last = Some((sheet, diagrams)),
    );
    let (sheet, known) = last.expect("a last reply");
    assert_eq!(seen(&sheet), ["[2]", "code 3x3", "code 4x4", "[1]", "[5]"]);
    assert_eq!(*engine.0.borrow(), ["2x2"], "止めた後は描かない");
    engine.0.borrow_mut().clear();
    let (sheets, _) = show(&engine, boxes(&["2x2", "3x3", "4x4", "1x1", "5x5"]), &known, 1.);
    assert_eq!(seen(&sheets[1]), ["[2]", "[3]", "[4]", "[1]", "[5]"]);
    assert_eq!(*engine.0.borrow(), ["3x3", "4x4"]);
}

#[test]
fn a_new_look_draws_everything_again() {
    let engine = Boxes::default();
    let (_, known) = show(&engine, boxes(&["1x1"]), &Diagrams::default(), 1.);
    let (sheets, _) = show(&engine, boxes(&["1x1"]), &known, 2.);
    assert_eq!((seen(&sheets[0]), engine.0.borrow().len()), (vec!["[1]".to_owned()], 2));
}

/// 項目や引用の中でも、左の縁にそろえ、印を失わない。
#[test]
fn diagrams_are_found_at_any_depth() {
    let item = Item { line: 0, check: None, blocks: vec![code("box", "9x9")] };
    let list = Content::List { first: None, is_loose: false, items: vec![item] };
    let document = Document { blocks: vec![Block::new(0, Content::Quote(vec![Block::new(0, list)]))] };
    let (sheets, _) = show(&Boxes::default(), document, &Diagrams::default(), 1.);
    let (line, _) = sheets[1].form.pictures[0];
    assert_eq!((sheets[1].text.as_str(), line), ("• \n", 1));
    let look = &sheets[1].form.looks[line];
    assert_eq!((look.indent, look.bars.as_slice()), (5, &[0][..]));
}

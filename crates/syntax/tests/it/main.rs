use editor::Face;
use proptest::prelude::*;
use syntax::Document;
use text::{Change, Text};

fn parse(language: &str, source: &str) -> Document {
    let mut d = Document::new(language).unwrap_or_else(|| panic!("{language}"));
    assert!(d.update(source.into(), None, &|| false));
    d
}

/// `word` に付く色。手前のもの。
fn face(language: &str, source: &str, word: &str) -> Option<Face> {
    let at = source.find(word).expect("word");
    let faces = parse(language, source).faces(0..source.len());
    faces.into_iter().rfind(|(r, _)| *r == (at..at + word.len())).map(|(_, f)| f)
}

#[test]
fn every_language_is_known_to_the_editor_and_works() {
    for name in syntax::LANGUAGES {
        assert!(editor::Language::all().iter().any(|l| l.name == *name), "{name}");
        assert!(Document::new(name).is_some(), "{name}");
    }
    assert!(Document::new("Text").is_none());
}

#[test]
fn words_get_their_meaning() {
    let rust = "// 注釈\nfn main() { let s: String = \"日本\"; MAX; }";
    assert_eq!(face("Rust", rust, "// 注釈"), Some(Face::Comment));
    assert_eq!(face("Rust", rust, "fn"), Some(Face::Keyword));
    assert_eq!(face("Rust", rust, "main"), Some(Face::Function));
    assert_eq!(face("Rust", rust, "String"), Some(Face::Type));
    assert_eq!(face("Rust", rust, "\"日本\""), Some(Face::String));
    assert_eq!(face("Rust", rust, "MAX"), Some(Face::Constant));
    assert_eq!(face("TypeScript", "const x: number = f(1);", "const"), Some(Face::Keyword));
    assert_eq!(face("TypeScript", "const x: number = f(1);", "f"), Some(Face::Function));
    assert_eq!(face("JSON", r#"{"key": 12}"#, "\"key\""), Some(Face::Property));
    assert_eq!(face("Python", "def f(): pass", "def"), Some(Face::Keyword));
    assert_eq!(face("TSX", "<div a={1}/>", "div"), Some(Face::Tag));
}

#[test]
fn only_the_asked_range_is_returned() {
    let source = "let a = 1;\n".repeat(1000);
    let faces = parse("JavaScript", &source).faces(5000..5100);
    assert!(!faces.is_empty() && faces.iter().all(|(r, _)| r.end > 4900 && r.start < 5200));
}

#[test]
fn a_cancelled_update_can_be_continued() {
    let source = "let a = 1;\n".repeat(20_000);
    let mut d = parse("JavaScript", "");
    let mut text = Text::from("");
    let change = replace(&mut text, 0..0, &source);
    assert!(!d.update(text.clone(), Some(&[change]), &|| true));
    let change = replace(&mut text, 0..3, "// ");
    assert!(d.update(text.clone(), Some(&[change]), &|| false));
    assert_eq!(d.faces(0..50), parse("JavaScript", &text.to_string()).faces(0..50));
}

fn replace(text: &mut Text, range: std::ops::Range<usize>, with: &str) -> Change {
    let range = text.clip(range);
    let (start_at, old_end_at) = (text.line_col(range.start), text.line_col(range.end));
    text.replace(range.clone(), with);
    Change {
        start: range.start,
        old_len: range.len(),
        new_len: with.len(),
        start_at,
        old_end_at,
        new_end_at: text.line_col(range.start + with.len()),
    }
}

proptest! {
    /// どう編集しても、色は本文の中の文字の境界に付く。
    /// (最初から解析した結果とは比べない。壊れた構文の直し方は解析の履歴で変わる)
    #[test]
    fn incremental_faces_stay_inside(edits in prop::collection::vec((0..80usize, 0..6usize, "[a-z\"/{}\n 日]{0,4}"), 1..12)) {
        let mut text = Text::from("fn a() { let s = \"語\"; }\n// x\nstruct B { c: u8 }\n");
        let mut d = parse("Rust", &text.to_string());
        for (at, len, with) in edits {
            let at = at.min(text.len());
            let end = (at + len).min(text.len());
            let change = replace(&mut text, at..end, &with);
            d.update(text.clone(), Some(&[change]), &|| false);
        }
        for (r, _) in d.faces(0..text.len()) {
            prop_assert!(r.end <= text.len() && text.floor(r.start) == r.start && text.floor(r.end) == r.end);
        }
    }
}

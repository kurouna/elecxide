//! 裏の仕事と、その返事。

use std::cell::RefCell;
use std::sync::Arc;

use document::{Draw, Fault};
use editor::{Format, GrepQuery, Ink, Manuscript, Reply, Task};
use git::Operation;
use host::process::control::Control;
use host::worker::preview::engines::Engines;
use host::worker::preview::figures::load;
use host::worker::tasks;

/// 仕事が返した、返事の数と、最後のものか。
fn replies(task: &Task) -> Vec<bool> {
    let said = RefCell::new(Vec::new());
    tasks::run(task, None, &crate::stopped(), |_: Reply, done| said.borrow_mut().push(done));
    said.into_inner()
}

/// 途中までの結果や終わりの知らせを待つ人がいるので、始まる前に止めた仕事も、最後の返事を 1 つだけ返す。
#[test]
fn a_task_stopped_before_it_starts_still_answers_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("a.txt"), "x").expect("write");
    let root = dir.path().to_owned();
    let query = GrepQuery {
        pattern: "x".into(),
        literal: true,
        case_sensitive: true,
        files: String::new(),
        dir: root.clone(),
    };
    let operation = Operation::Commit { message: "x".into() };
    for task in [
        Task::Grep(query),
        Task::Git { root: root.clone(), is_trusted: true, operation },
        Task::Shell { dir: root.clone() },
        Task::Agent { line: "exit 1".into(), dir: root.clone() },
        Task::ListFiles { dir: root.clone() },
        Task::Compare { old: "a".into(), new: "b".into(), options: compare::Options::default() },
        Task::CompareFolders { old: root.clone(), new: root.clone() },
        typeset_task("# a"),
        Task::Stat(vec![root]),
    ] {
        assert_eq!(replies(&task), [true], "{task:?}");
    }
}

fn typeset_task(source: &str) -> Task {
    let ink = ink();
    let manuscript = Manuscript::Text(source.into(), Format::Markdown);
    Task::Typeset { manuscript, ink, dir: None, drawings: Arc::default() }
}

fn ink() -> Ink {
    let (background, foreground) = (style::Color(0xff), style::Color(0xffff_ffff));
    Ink { background, foreground, is_dark: true, font: String::new(), size: 14. }
}

fn typeset(source: &str) -> editor::Sheet {
    let found = RefCell::new(None);
    tasks::run(&typeset_task(source), None, &Control::default(), |reply, _| {
        if let Reply::Typeset { sheet, .. } = reply {
            found.replace(Some(*sheet));
        }
    });
    found.into_inner().expect("a sheet")
}

/// 言葉は、名前でも拡張子でも書ける。知らない言葉は、色を付けずに出す。
#[test]
fn code_blocks_are_colored_by_their_language() {
    for language in ["rust", "RS", "Rust", "js", "python"] {
        let sheet = typeset(&format!("- a\n\n  ```{language}\n  \"text\"\n  ```\n"));
        let is_text = |at: &std::ops::Range<usize>| &sheet.text[at.clone()] == "\"text\"";
        let colored = sheet.spans.iter().any(|(at, face)| *face == style::Face::String && is_text(at));
        assert!(colored, "{language}: {:?}", sheet.spans);
    }
    assert!(typeset("```nothing\n\"text\"\n```\n").spans.is_empty());
}

/// 道具がどう失敗しても、理由になって返る。
#[test]
fn an_engine_cannot_break_the_preview() {
    fn good(source: &str, _: &Ink) -> Result<String, Fault> {
        Ok(format!("<svg width='{source}' height='5'><image href='//host/a'/></svg>"))
    }
    fn stops(_: &str, _: &Ink) -> Result<String, Fault> {
        panic!("a bug of the engine")
    }
    fn empty(_: &str, _: &Ink) -> Result<String, Fault> {
        Ok(String::new())
    }
    let engines = Engines(&[("good", good), ("stops", stops), ("empty", empty)]);
    let draw = |language: &str, source: &str| engines.draw(language, source, &ink());
    let picture = draw("good", "7").expect("a picture");
    assert_eq!((picture.width, load(&picture).expect("bytes").windows(4).any(|b| b == b"host")), (7., false));
    let is_engine = |fault: Result<_, _>| matches!(fault, Err(Fault::Engine(_)));
    assert!(is_engine(draw("stops", "a")) && is_engine(draw("empty", "a")) && is_engine(draw("none", "a")));
    assert!(matches!(draw("good", &"a".repeat(100_000)), Err(Fault::Source(_))));
    assert!(engines.knows("good") && !engines.knows("none"));
}

//! 裏の色分けと見出しが届き、本文に付いてくること。

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::channel;

use editor::Input;
use host::{Paths, Session};
use style::Face;
use testkit::FakeHost;

use crate::session::{Running, panel_rows, start};

#[test]
fn colours_arrive_and_follow_typing() {
    let mut r = start(&[("a.rs", "fn a() {}\n")], &["a.rs"]);
    let keyword = |s: &Session| {
        let frame = s.frame(&editor::Cells { tab_width: 4 });
        frame.windows[0].rows[0].spans.iter().find(|(_, f)| *f == Face::Keyword).map(|(r, _)| r.clone())
    };
    r.until("色分け", |s| keyword(s) == Some(0..2));
    r.keys("Space Space");
    assert_eq!(keyword(&r.session), Some(2..4), "届くまでは前の色をずらす");
    r.keys("C-e Enter");
    for c in "let x".chars() {
        let _ = r.session.handle(Input::Text(c.into()), &mut r.host);
    }
    r.until("2 行目の色", |s| {
        let frame = s.frame(&editor::Cells { tab_width: 4 });
        frame.windows[0].rows[1].spans.iter().any(|(r, f)| *f == Face::Keyword && *r == (0..3))
    });
}

/// Markdown の見出しは行から、色は木から求める。どちらも届き、見出しを頼んだ後の編集にも色が付いてくる。
#[test]
fn a_document_has_both_colours_and_headings() {
    let mut r = start(&[("a.md", "# 題\n\n*a* b\n")], &["a.md"]);
    let faces = |s: &Session, row: usize, wanted: Face| {
        let frame = s.frame(&editor::Cells { tab_width: 4 });
        let main = frame.windows.iter().find(|w| w.rows.iter().any(|row| row.text.contains("*a*")));
        let spans = main.and_then(|w| w.rows.get(row)).map(|row| row.spans.iter());
        spans.into_iter().flatten().filter(|(_, face)| *face == wanted).count()
    };
    r.until("文の中の色", |s| faces(s, 0, Face::Heading) == 1 && faces(s, 2, Face::Emphasis) == 1);
    r.keys("C-c o");
    r.until("見出し", |s| {
        let frame = s.frame(&editor::Cells { tab_width: 4 });
        frame
            .windows
            .iter()
            .any(|w| w.mode_line.name != "a.md" && w.rows.iter().any(|row| row.text.contains("題")))
    });
    r.keys("C-x o M-> *");
    for c in "c*".chars() {
        let _ = r.session.handle(Input::Text(c.into()), &mut r.host);
    }
    r.until("足した行の色", |s| faces(s, 3, Face::Emphasis) == 1);
}

#[test]
fn colours_come_back_when_turned_on_again() {
    let mut r = start(&[("a.rs", "fn a() {}\n"), ("config.json", r#"{"fontLockMode": false}"#)], &["a.rs"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.rs");
    let is_coloured = |s: &Session| {
        let frame = s.frame(&editor::Cells { tab_width: 4 });
        frame.windows[0].rows[0].spans.iter().any(|(_, f)| *f == Face::Keyword)
    };
    assert!(!is_coloured(&r.session));
    r.run("font-lock-mode");
    r.until("色分け", is_coloured);
}

#[test]
fn headings_arrive_and_follow_the_text() {
    let mut r = start(&[("a.md", "# One\n"), ("b.rs", "fn two() {}\n"), ("c.txt", "x")], &["a.md"]);
    let shows = |s: &Session, wanted: &str| {
        let frame = s.editor().frame(&FakeHost::default());
        let panel = frame.windows.iter().find(|w| w.is_panel);
        panel.is_some_and(|w| w.rows.iter().any(|row| row.text.trim() == wanted))
    };
    r.until("読み込み", |s| s.editor().buffer().name == "a.md");
    r.keys("C-c o s C-x o");
    r.until("見出し", |s| shows(s, "One"));
    r.keys("M-> # Space N e w");
    r.until("足した見出し", |s| shows(s, "New"));
    r.keys("C-x C-f b . r s Enter");
    r.until("別のバッファの見出し", |s| shows(s, "two"));
    r.keys("C-x b a . m d Enter");
    r.until("戻ったバッファの見出し", |s| shows(s, "New"));
    r.keys("C-x C-f c . t x t Enter");
    r.until("見出しの無い種類", |s| shows(s, "No outline for this kind of text"));
}

/// 色分けの途中で落ちても、見出しを待たせたままにしない。落ちた後も、ほかのものは求め続ける。
#[test]
fn an_analysis_that_falls_leaves_nobody_waiting() {
    let dir = tempfile::tempdir().expect("dir");
    fs::write(dir.path().join("a.md"), "# One\n").expect("write");
    let root = dir.path().to_owned();
    let paths =
        Paths { config: root.clone(), home: root.clone(), current: root, program: None, helpers: Vec::new() };
    let (sender, woken) = channel();
    let falls = Arc::new(AtomicBool::new(false));
    let (is_to_fall, just_fell) = (falls.clone(), AtomicBool::new(false));
    // 色を知らせた所で落ちる
    let wake = Arc::new(move || {
        let _ = sender.send(());
        let is_analyst = std::thread::current().name() == Some("analyst");
        // 落ちたことの知らせだけは通す。1 度だけ落とすと、前の見出しの知らせで使い切ることがある
        if is_analyst && !just_fell.swap(false, SeqCst) && is_to_fall.load(SeqCst) {
            just_fell.store(true, SeqCst);
            panic!("on purpose");
        }
    });
    let session = Session::with_engine(&paths, vec!["a.md".into()], wake, Box::new(host::engine_of));
    let mut r = Running { session, host: FakeHost::default(), woken, dir };
    r.until("読み込み", |s| s.editor().buffer().name == "a.md");
    r.keys("C-c o s C-x o");
    r.until("見出し", |s| panel_rows(s).contains(&"One".to_owned()));
    falls.store(true, SeqCst);
    r.keys("x");
    r.until("見出しは無いという答え", |s| {
        panel_rows(s).iter().any(|row| row.starts_with("No outline"))
    });
    falls.store(false, SeqCst);
    r.keys("Backspace");
    r.until("次の見出し", |s| panel_rows(s).contains(&"One".to_owned()));
}

/// 履歴を再生するための写しは、バッファの一覧に出ない。それでも色は付く。
#[test]
fn a_replay_is_coloured() {
    let mut r = start(&[], &["a.rs"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.rs");
    r.keys("f n Space a ( ) ; Enter x C-u 1 0 0 0 M-x");
    "playback-history".chars().for_each(|c| r.keys(&c.to_string()));
    r.keys("Enter");
    r.until("再生の途中の色", |s| {
        let frame = s.editor().frame(&FakeHost::default());
        let rows = &frame.windows[0].rows;
        rows.len() == 1 && rows[0].spans.iter().any(|(_, face)| *face == Face::Keyword)
    });
    assert!(r.session.editor().message().is_none(), "まだ再生している");
}

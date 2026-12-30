//! 図と、その置き場所。

use std::sync::Arc;

use editor::{Diagrams, Effect, HostEvent, Input, Reply, Sheet, Task};
use proptest::prelude::*;
use testkit::Harness;

use super::{open, preview, resize, window};

fn boxed(size: &str) -> String {
    format!("```box\n{size}\n```\n")
}

/// 絵の上端の段、左端、大きさ。
fn pictures(h: &Harness) -> Vec<(i64, f32, f32, f32)> {
    window(h).pictures.iter().map(|p| (p.row, p.x, p.width, p.height)).collect()
}

fn scroll(h: &mut Harness, rows: f64) {
    let window = h.window();
    let _ = h.send(Input::Scroll { window, rows });
}

#[test]
fn a_picture_takes_the_rows_it_needs() {
    let h = preview(40, 20, &format!("a\n\n{}\nb\n", boxed("10x5")));
    assert_eq!(pictures(&h), [(2, 0., 10., 5.)]);
    let texts: Vec<_> = window(&h).rows.iter().map(|r| r.text.clone()).collect();
    assert_eq!(texts, ["a", "", "", "", "", "", "", "", "b"]);
    assert!(window(&h).codes.is_empty(), "描けた図には、写すボタンを出さない");
}

#[test]
fn a_picture_shrinks_to_be_seen_whole() {
    let mut h = preview(40, 20, &boxed("80x10"));
    assert_eq!(pictures(&h), [(0, 0., 40., 5.)], "幅に合わせる");
    resize(&mut h, 40, 3);
    assert_eq!(pictures(&h), [(0, 0., 32., 4.)], "高さにも合わせる");
    // 項目の中では、下げた所から
    let h = preview(43, 20, &format!("- a\n\n  {}", boxed("80x10").replace('\n', "\n  ")));
    assert_eq!(pictures(&h), [(2, 3., 40., 5.)]);
}

#[test]
fn a_picture_scrolls_by_parts() {
    let mut h = preview(40, 10, &format!("{}\n{}", boxed("10x8"), "text\n\n".repeat(20)));
    scroll(&mut h, 3.);
    assert_eq!(pictures(&h)[0].0, -3);
    scroll(&mut h, 4.);
    assert_eq!(pictures(&h)[0].0, -7);
    scroll(&mut h, 1.);
    assert!(pictures(&h).is_empty(), "見えなくなった");
    scroll(&mut h, -8.);
    assert_eq!(pictures(&h)[0].0, 0);
}

#[test]
fn the_cursor_steps_over_a_picture() {
    let mut h = preview(40, 20, &format!("a\n\n{}\nb\n", boxed("10x5")));
    h.keys("C-n C-n C-n C-n");
    assert_eq!(h.state(), "a\n\n\n\n|b");
    h.keys("C-p C-p");
    assert_eq!(h.state(), "a\n\n|\n\nb");
    assert_eq!(window(&h).cursor.map(|c| c.row), Some(2));
}

#[test]
fn a_mistake_is_told_and_the_code_can_be_copied() {
    let mut h = preview(40, 20, &boxed("oops"));
    assert_eq!(h.text(), "not a box: oops\n\noops");
    h.keys("n n w");
    assert_eq!(h.host.clipboard.as_deref(), Some("oops"));
}

/// 頼んだ仕事の番号を、頼んだ順に。
fn asked(h: &Harness) -> Vec<editor::Request> {
    let request = |e: &Effect| match e {
        Effect::Start(request, Task::Typeset { .. }) => Some(*request),
        _ => None,
    };
    h.held.iter().filter_map(request).collect()
}

fn answer(h: &mut Harness, request: editor::Request, text: &str, done: bool) {
    let reply = Reply::Typeset { sheet: Sheet::plain(text).into(), diagrams: Arc::new(Diagrams::default()) };
    let _ = h.send(Input::Host(HostEvent::Reply { request, reply, done }));
}

/// 図を描き終えるのを待たずに、打った文字を見せる。
#[test]
fn typing_does_not_wait_for_a_slow_diagram() {
    let mut h = Harness::default();
    resize(&mut h, 120, 20);
    open(&mut h, "a.md", "x\n");
    h.keys("C-x 3 C-x o C-c v C-x o");
    h.hold = true;
    h.type_text("1");
    let [first] = asked(&h)[..] else { panic!("one task") };
    h.type_text("2");
    assert_eq!(asked(&h).len(), 1, "まだ何も見せていないので、返事を待つ");
    answer(&mut h, first, "early", false);
    let other = |h: &Harness| {
        h.frame().windows.iter().find(|w| w.id != h.window()).expect("two").rows[0].text.clone()
    };
    assert_eq!(
        (other(&h).as_str(), asked(&h).len()),
        ("early", 2),
        "本文が進んでいるので、図をやめて頼み直す"
    );
    assert!(h.effects.iter().any(|e| matches!(e, Effect::Cancel(request) if *request == first)));
    answer(&mut h, first, "late", true);
    assert_eq!(other(&h), "early", "やめた仕事の返事は使わない");
    let second = asked(&h)[1];
    answer(&mut h, second, "shown", false);
    assert_eq!(asked(&h).len(), 2, "変わっていなければ、描き終えるのを待つ");
    answer(&mut h, second, "drawn", true);
    assert_eq!((other(&h).as_str(), asked(&h).len()), ("drawn", 2));
}

#[test]
fn a_new_theme_draws_diagrams_again() {
    let mut h = preview(40, 20, &boxed("10x5"));
    h.hold = true;
    let mut settings = h.editor.settings().clone();
    h.editor.configure(settings.clone());
    h.keys("C-n");
    assert!(asked(&h).is_empty());
    settings.theme = "classic".into();
    h.editor.configure(settings);
    h.keys("C-n");
    assert_eq!(asked(&h).len(), 1);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// どこまで送っても、見えている絵は段と一緒に動き、つまみは戻らない。
    #[test]
    fn pictures_move_with_the_rows(
        parts in prop::collection::vec(prop_oneof!["[a-c ]{1,60}", "([1-9]0?x[1-9][0-9]?)".prop_map(|s| boxed(&s))], 1..12),
        steps in prop::collection::vec(-9.0..9f64, 1..20),
    ) {
        let mut h = preview(30, 7, &parts.join("\n\n"));
        for step in steps {
            let before = (window(&h).scroll, pictures(&h));
            scroll(&mut h, step);
            let w = window(&h);
            let now = w.scroll.map_or(0., |s| s.1);
            let then = before.0.map_or(0., |s| s.1);
            prop_assert!(if step > 0. { now >= then - 1e-6 } else { now <= then + 1e-6 }, "{step}: {then} {now}");
            for p in &w.pictures {
                let end = p.row + p.height.ceil() as i64;
                prop_assert!(p.row < w.rows.len() as i64 && end > 0, "見えていない絵: {p:?}");
                prop_assert!(p.height <= w.body.height && p.x + p.width <= 30.01, "はみ出す: {p:?}");
            }
        }
    }
}

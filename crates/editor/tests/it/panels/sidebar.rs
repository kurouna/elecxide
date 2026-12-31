//! サイドバー。元: elecxzy `hooks/use*Sidebar*.test.ts`、`App.sidebar*.dom.test.ts`

use editor::{BufferKind, Cells, Effect, Input, Rect, Sizes, Store, WindowFrame, WindowId};
use proptest::prelude::*;
use serde_json::{Value, json};
use settings::Settings;
use style::Face;
use testkit::{Harness, SIZES, WideBands, root};

/// 出ているサイドバーの題と、選ばれているか。上から、左、右の順。
fn panels(h: &Harness) -> Vec<(String, bool)> {
    let is_panel = |w: &&WindowFrame| w.is_panel;
    let frame = h.frame();
    frame.windows.iter().filter(is_panel).map(|w| (w.mode_line.name.clone(), w.is_active)).collect()
}

fn frame_of(h: &Harness, title: &str) -> WindowFrame {
    let found = h.frame().windows.into_iter().find(|w| w.is_panel && w.mode_line.name == title);
    found.unwrap_or_else(|| panic!("{title}: {:?}", panels(h)))
}

fn lines(h: &Harness, title: &str) -> Vec<String> {
    frame_of(h, title).rows.into_iter().map(|r| r.text).collect()
}

/// 選ばれている行。
fn line(h: &Harness, title: &str) -> String {
    let w = frame_of(h, title);
    w.rows[w.cursor.expect("cursor").row].text.trim().to_owned()
}

/// 本文のペインのバッファ。
fn shown(h: &Harness) -> Vec<String> {
    let frame = h.frame();
    frame.windows.iter().filter(|w| !w.is_panel).map(|w| w.mode_line.name.clone()).collect()
}

fn full(name: &str) -> String {
    root().join(name).to_string_lossy().into_owned()
}

/// `one`、`two`、`three` の順に切り取った。
fn killed() -> Harness {
    let mut h = Harness::new("|one\ntwo\nthree\n");
    h.keys("C-u 3 C-k");
    let mut h = Harness::new("|one\ntwo\nthree\n");
    for _ in 0..3 {
        h.keys("C-Space C-e M-w C-n C-a");
    }
    h
}

#[test]
fn one_command_shows_selects_and_hides() {
    let mut h = killed();
    h.keys("C-c y");
    assert_eq!(panels(&h), [("Kill Ring".into(), true)]);
    assert_eq!(lines(&h, "Kill Ring"), ["three", "two", "one"]);
    h.keys("C-x o");
    assert_eq!(panels(&h), [("Kill Ring".into(), false)], "C-x o は本文へ戻る");
    h.keys("C-c y");
    assert_eq!(panels(&h), [("Kill Ring".into(), true)]);
    h.keys("C-c y");
    assert_eq!(panels(&h), []);
    for key in ["q", "C-g", "Escape", "C-q"] {
        assert_eq!(panels(h.keys("C-c y").keys(key)), [], "{key}");
    }
    assert_eq!(h.text(), "one\ntwo\nthree\n");
}

#[test]
fn choosing_inserts_and_hides() {
    let mut h = killed();
    h.keys("M-< C-c y j j Enter");
    assert_eq!((h.state().as_str(), panels(&h).len()), ("one|one\ntwo\nthree\n", 0));
    h.keys("C-c y C-n C-p ArrowDown k M-> f");
    assert_eq!(h.text(), "oneoneone\ntwo\nthree\n");
    h.command("read-only-mode").keys("C-c y Enter");
    assert_eq!((h.message(), h.text().as_str()), ("Buffer is read-only", "oneoneone\ntwo\nthree\n"));
}

#[test]
fn a_pinned_panel_stays() {
    let mut h = killed();
    h.keys("C-c y s");
    let pinned = |h: &Harness| {
        let last = h.effects.iter().rev().find_map(|e| match e {
            Effect::Remember { store: Store::State, key: "pinnedPanels", value } => Some(value.clone()),
            _ => None,
        });
        last.unwrap_or(Value::Null)
    };
    assert_eq!(pinned(&h), json!(["kill-ring"]));
    h.keys("Enter");
    assert_eq!(panels(&h), [("Kill Ring".into(), false)], "確定しても残る");
    h.keys("C-c y q");
    assert_eq!(panels(&h), [("Kill Ring".into(), false)], "q は本文へ戻るだけ");
    h.keys("C-c y C-c y");
    assert_eq!(panels(&h), [], "同じキーなら隠せる");
    h.keys("C-c y s");
    assert_eq!(pinned(&h), json!([]));

    let mut h = killed();
    let state = json!({ "pinnedPanels": ["registers", "no such", "kill-ring"] });
    h.editor.restore(state.as_object().expect("object"));
    let _ = h.send(Input::Resize { width: 80., height: 26., line_height: 1., sizes: SIZES });
    assert_eq!(panels(&h), [("Kill Ring".into(), false), ("Registers".into(), false)], "起動したときに出る");
}

/// 一覧の行の高さは、本文の字の大きさによらない。押した所の行が選ばれる。
#[test]
fn a_list_keeps_its_lines_when_the_text_grows() {
    let mut h = killed();
    // 留めておけば、選んでも閉じない
    h.keys("C-c y s");
    for line_height in [10., 40.] {
        let sizes = Sizes { list_line: 20., list_margin: 7., ..SIZES };
        let _ = h.send(Input::Resize { width: 800., height: 400., line_height, sizes });
        let f = h.frame();
        let w = f.windows.iter().find(|w| w.is_list).expect("list").clone();
        assert_eq!((w.line_height, w.gutter), (20., 7.));
        let text = f.windows.iter().find(|w| !w.is_panel).expect("text");
        assert_eq!((text.line_height, text.gutter), (line_height, 1.));
        for row in [2, 1] {
            let y = w.body.y + w.edge + row as f32 * 20. + 15.;
            let _ = h.send(Input::Click { window: w.id, x: w.rect.x + 9., y, extend: false, clicks: 1 });
            let now = h.frame().windows.into_iter().find(|n| n.id == w.id).expect("list");
            assert_eq!(now.cursor.expect("cursor").row, row, "{line_height}");
        }
    }
}

/// 右の余白 (スクロールバーの幅) も、一覧の書体で決める。
#[test]
fn a_list_has_the_right_margin_of_its_own_font() {
    let mut h = killed();
    h.keys("C-c y");
    let f = h.editor.frame(&WideBands(Cells { tab_width: 4 }));
    let right = |is_list| f.windows.iter().find(|w| w.is_list == is_list).expect("pane").right;
    assert_eq!(right(true), right(false) * 2.);
}

#[test]
fn several_can_be_shown_at_once() {
    let mut h = killed();
    h.keys("C-c y C-c r C-c c");
    let shown: Vec<_> = panels(&h);
    assert_eq!(shown.iter().filter(|(_, focused)| *focused).count(), 1);
    assert_eq!(shown.len(), 3);
    let frame = h.frame();
    let area: f32 = frame.windows.iter().map(|w| w.rect.width * w.rect.height).sum();
    assert!((area - 80. * 25.).abs() < 0.01, "すき間も重なりも無い: {area}");
    let text = frame.windows.iter().find(|w| !w.is_panel).expect("text").rect;
    assert!(text.width >= 40., "本文の幅は半分より狭くならない");
    let left = frame.windows.iter().filter(|w| w.is_panel && w.rect.x == 0.).map(|w| w.rect);
    let left: Vec<Rect> = left.collect();
    assert!(left.windows(2).all(|p| p[0].height == p[1].height), "縦に等しく分ける");
}

#[test]
fn what_is_listed_follows_the_editor() {
    let mut h = killed();
    h.keys("C-c y j s C-x o");
    assert_eq!(line(&h, "Kill Ring"), "two");
    h.keys("M-< C-Space C-f M-w");
    assert_eq!(lines(&h, "Kill Ring"), ["o", "three", "two", "one"]);
    assert_eq!(line(&h, "Kill Ring"), "two", "増えても、選んでいる行は変わらない");
}

#[test]
fn recent_files_are_shown_before_opening() {
    let mut h = Harness::new("|test");
    h.open("a.txt", "a|");
    h.open("b.txt", "b|");
    h.keys("C-c c");
    let names =
        |h: &Harness| lines(h, "Recent Files").iter().map(|l| l.trim()[..5].to_owned()).collect::<Vec<_>>();
    assert_eq!(names(&h), ["b.txt", "a.txt", "test."]);
    h.keys("j Space");
    assert_eq!((shown(&h), panels(&h)), (vec!["a.txt".into()], vec![("Recent Files".into(), true)]));
    assert_eq!(names(&h)[0], "b.txt", "見るだけなら順は変わらない");
    h.keys("q");
    assert_eq!((shown(&h), panels(&h).len()), (vec!["b.txt".into()], 0), "やめれば元のファイルに戻る");
    h.keys("C-c c j Space Enter");
    assert_eq!((shown(&h), panels(&h).len()), (vec!["a.txt".into()], 0));
    h.keys("C-c c");
    assert_eq!(names(&h)[0], "a.txt");
}

#[test]
fn a_click_chooses() {
    let mut h = Harness::new("|test");
    h.open("a.txt", "a|");
    h.keys("C-x 3 C-c c s C-g");
    let w = frame_of(&h, "Recent Files");
    let press = |h: &mut Harness, window: WindowId, y: f32| {
        let _ = h.send(Input::Click { window, x: w.rect.x + 1., y: w.body.y + y, extend: false, clicks: 1 });
    };
    assert_eq!(w.body.y, w.rect.y + 1., "題は上");
    press(&mut h, w.id, 1.5);
    assert_eq!(shown(&h), ["test.txt", "a.txt"], "最後に選んだ本文のペインに出る");
    assert_eq!(panels(&h), [("Recent Files".into(), false)]);
    press(&mut h, w.id, 20.);
    assert_eq!(panels(&h), [("Recent Files".into(), true)], "行の無い所なら選ぶだけ");
}

#[test]
fn bookmarks_are_listed_and_removed() {
    let mut h = Harness::new("|test");
    h.keys("C-c b");
    assert_eq!(lines(&h, "Bookmarks"), ["No bookmarks yet (C-x r m to add one)"]);
    h.keys("Enter");
    assert_eq!(h.message(), "Nothing to visit on this line");
    h.keys("q C-x r m");
    h.open("b.txt", "b|");
    h.keys("C-x r m C-x r m");
    assert_eq!(h.message(), format!("Already bookmarked: {}", full("b.txt")));
    h.keys("C-x r l");
    assert_eq!(lines(&h, "Bookmarks").len(), 2);
    assert!(line(&h, "Bookmarks").starts_with("test.txt"));
    h.keys("m");
    assert_eq!(h.message(), format!("Bookmark removed: {}", full("test.txt")));
    assert!(line(&h, "Bookmarks").starts_with("b.txt"));
    h.keys("C-c c m");
    assert_eq!(h.message(), format!("Bookmark removed: {}", full("b.txt")), "最近のファイルからも外せる");
}

#[test]
fn registers_are_used_by_what_they_hold() {
    let mut h = Harness::new("¦ab|c\nd");
    h.keys("C-x r s t C-n C-x r Space p M-< C-c r");
    assert_eq!(lines(&h, "Registers"), ["p  test.txt:2", "t  ab"]);
    h.keys("Enter");
    assert_eq!((h.state().as_str(), panels(&h).len()), ("abc\nd|", 0));
    h.keys("C-c r j Enter");
    assert_eq!(h.text(), "abc\ndab");
}

#[test]
fn window_commands_leave_panels_alone() {
    let mut h = killed();
    h.keys("C-c y s C-x 3");
    assert_eq!((shown(&h).len(), panels(&h)), (2, vec![("Kill Ring".into(), false)]), "分かれるのは本文");
    h.keys("C-c y C-x 1");
    assert_eq!((shown(&h).len(), panels(&h).len()), (1, 1));
    h.keys("C-c ArrowLeft");
    assert_eq!((shown(&h).len(), panels(&h).len()), (2, 1), "winner は本文だけを戻す");
    h.keys("C-c y C-x 0");
    assert_eq!((shown(&h).len(), panels(&h).len()), (2, 0), "選んでいるサイドバーを閉じる");
    h.keys("C-c y C-x b").type_text("*scratch*").keys("Enter");
    assert_eq!((shown(&h)[0].as_str(), panels(&h).len()), ("*scratch*", 1), "ほかのバッファは本文に出る");
}

#[test]
fn a_panel_is_not_one_of_the_buffers() {
    let mut h = killed();
    h.keys("C-c y");
    assert!(h.editor.buffers().all(|(_, b)| b.kind != BufferKind::Panel));
    h.type_text("x").keys("C-d");
    assert_eq!(h.message(), "Buffer is read-only");
    assert_eq!(h.text(), "three\ntwo\none");
    assert!(!h.editor.accepts_text(), "キーをそのまま受け取る");
    h.keys("C-x k");
    assert_eq!(h.editor.prompt().expect("prompt").0, "Kill buffer (default test.txt): ");
    h.keys("C-g C-c y C-c y C-x C-b");
    assert!(!h.text().contains("Kill Ring"));
}

#[test]
fn the_chosen_line_stands_out() {
    let mut h = killed();
    h.editor.configure(Settings { line_numbers: true, line_wrapping: true, ..Settings::default() });
    h.keys("C-c y j");
    let tints = |h: &Harness| frame_of(h, "Kill Ring").rows.iter().map(|r| r.tint).collect::<Vec<_>>();
    assert_eq!(tints(&h), [None, Some(Face::Selected), None]);
    assert!(frame_of(&h, "Kill Ring").rows.iter().all(|r| r.number.is_none()));
    h.keys("C-x o");
    assert_eq!(tints(&h), [None, Some(Face::CurrentLine), None]);
}

/// すべてのコマンドを、サイドバーを選んだまま実行しても、サイドバーの中身とバッファの一覧は壊れない。
#[test]
fn no_command_breaks_a_panel() {
    let names: Vec<_> = Harness::new("").editor.commands().iter().map(|c| c.name).collect();
    // 本文のペインが 2 つあると、選んでいないペインを消したり分けたりできる
    for (name, before) in names.iter().flat_map(|name| [(name, "C-c y s"), (name, "C-x 2 C-c y s")]) {
        let mut h = killed();
        h.keys(before);
        let window = h.editor.windows().focus();
        h.command(name).type_text("x").keys("Enter C-g C-g");
        assert!(h.editor.buffers().all(|(_, b)| b.kind != BufferKind::Panel), "{name}");
        for w in h.frame().windows {
            assert_eq!(
                w.is_panel,
                w.id == window || panels(&h).iter().any(|(t, _)| *t == w.mode_line.name),
                "{name}"
            );
        }
        if let Some((title, _)) = panels(&h).first().filter(|(t, _)| t == "Kill Ring") {
            assert!(lines(&h, title).iter().any(|l| l == "one") || name.contains("kill-ring"), "{name}");
        }
    }
}

proptest! {
    #[test]
    fn panels_survive_random_keys(
        keys in prop::collection::vec(prop_oneof![
            "C-c y", "C-c r", "C-c c", "C-c b", "q", "s", "j", "k", "m", "Space", "Enter", "C-g", "C-x o",
            "C-x 0", "C-x 1", "C-x 2", "C-x 3", "C-c ArrowLeft", "C-c ArrowRight", "C-x k Enter", "C-x r m",
            "C-Space C-f M-w", "C-x r Space a", "C-x r j a", "C-x r w w", "C-x r j w", "C-x C-b", "x",
            "C-x w r ArrowRight",
        ], 0..60),
    ) {
        let mut h = Harness::new("|one\ntwo");
        h.open("b.txt", "b|");
        for key in keys {
            h.keys(&key);
            let frame = h.frame();
            prop_assert_eq!(frame.windows.iter().filter(|w| w.is_active).count(), 1);
            let area: f32 = frame.windows.iter().map(|w| w.rect.width * w.rect.height).sum();
            prop_assert!((area - 80. * 25.).abs() < 0.1);
            let titles: Vec<_> = panels(&h).into_iter().map(|(t, _)| t).collect();
            let unique: std::collections::BTreeSet<_> = titles.iter().collect();
            prop_assert_eq!(unique.len(), titles.len());
        }
    }
}

/// 留めたサイドバーを送って読んでいる間に中身が増えても、読んでいる所は動かない。
#[test]
fn a_refresh_does_not_scroll_a_panel() {
    let mut h = Harness::new(&format!("|{}", (0..100).map(|n| format!("w{n}\n")).collect::<String>()));
    for _ in 0..50 {
        h.keys("C-Space C-e M-w C-n C-a");
    }
    h.keys("C-c y s C-x o");
    let window = frame_of(&h, "Kill Ring").id;
    let _ = h.send(Input::Scroll { window, rows: 20. });
    let first = lines(&h, "Kill Ring")[0].clone();
    h.keys("C-Space C-e M-w");
    assert_eq!(lines(&h, "Kill Ring")[0], first);
}

/// 版を足し合わせると、違う変わり方が同じ値になることがある。
#[test]
fn the_register_panel_notices_every_change() {
    let mut h = Harness::new("a\nb\n|c");
    h.keys("C-x r Space p C-c r s C-x o M-<").type_text("\n").type_text("\n");
    assert!(lines(&h, "Registers")[0].contains(":5"), "{:?}", lines(&h, "Registers"));
}

/// サイドバーから呼ぶと、閉じるのはサイドバー。見えない所で本文のペインを閉じない。
#[test]
fn quitting_the_window_closes_the_panel_itself() {
    let mut h = Harness::new("|a");
    h.keys("C-x 2 C-c y").command("quit-window");
    assert!(panels(&h).is_empty());
    assert_eq!(h.frame().windows.len(), 2);
    h.command("quit-window");
    assert_eq!(h.frame().windows.len(), 1);
}

#[test]
fn a_bookmark_is_added_and_removed_by_one_command() {
    let mut h = Harness::new("|test");
    h.command("bookmark-toggle").command("browse-bookmarks");
    assert!(line(&h, "Bookmarks").starts_with("test.txt"));
    h.command("browse-bookmarks");
    assert!(panels(&h).is_empty(), "もう 1 度で隠れる");
    h.command("bookmark-toggle").command("browse-bookmarks");
    assert_eq!(lines(&h, "Bookmarks"), ["No bookmarks yet (C-x r m to add one)"]);
}

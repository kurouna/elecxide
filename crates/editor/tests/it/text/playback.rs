//! 編集の履歴の再生。
//! 元: elecxzy `keybinds/PlaybackCommands.test.ts`

use std::time::Duration;

use editor::{Effect, Input, Outcome};
use settings::Settings;
use testkit::{Harness, root};

const PLAY: &str = "playback-history";

/// 3 回の undo に分かれた編集。
fn edited() -> Harness {
    let mut h = Harness::with_settings(Settings { auto_save: false, ..Settings::default() });
    h.open("test.txt", "a|");
    h.type_text("b").command("newline").type_text("c");
    assert_eq!(h.state(), "ab\nc|");
    h
}

/// 次に進めるまでの時間。再生していなければ `None`。
fn interval(h: &Harness) -> Option<Duration> {
    h.effects.iter().rev().find_map(|e| match e {
        Effect::Timer { after, .. } if *after <= Duration::from_secs(1) => Some(*after),
        _ => None,
    })
}

fn bottom(h: &Harness) -> String {
    match h.frame().bottom {
        editor::Bottom::Echo(text) => text,
        other => panic!("{other:?}"),
    }
}

/// 画面に見えている本文。
fn shown(h: &Harness) -> String {
    let frame = h.frame();
    let window = frame.windows.iter().find(|w| !w.is_panel).expect("a window");
    window.rows.iter().map(|row| row.text.as_str()).collect::<Vec<_>>().join("\n")
}

#[test]
fn the_edits_are_shown_again_one_undo_at_a_time() {
    let mut h = edited();
    h.command(PLAY);
    assert_eq!((shown(&h).as_str(), bottom(&h).as_str()), ("a", "Playback 0/3, 50 ms (any key stops it)"));
    for expected in ["ab", "ab\n", "ab\nc"] {
        assert_eq!(interval(&h), Some(Duration::from_millis(50)));
        h.elapse();
        assert_eq!(shown(&h), expected);
    }
    h.elapse();
    assert_eq!((h.message(), h.state().as_str()), ("Playback finished", "ab\nc|"));
    assert_eq!(interval(&h), None, "もう進めない");
    h.command("undo");
    assert_eq!(h.text(), "ab\n", "履歴は、そのまま残る");
}

/// 見終わった所へ、カーソルも選択も、やり直せる分も戻る。
#[test]
fn nothing_is_lost_by_watching() {
    let mut h = edited();
    h.command("undo").keys("C-a C-Space C-f");
    let before = h.state();
    h.command(PLAY);
    assert_eq!(bottom(&h), "Playback 0/2, 50 ms (any key stops it)", "戻した分は、まだ起きていない");
    h.elapse();
    h.keys("x");
    assert_eq!((h.state(), h.message()), (before, "Playback stopped"));
    h.command("redo");
    assert_eq!(h.text(), "ab\nc");
}

#[test]
fn a_plain_key_or_a_click_only_stops_it() {
    let window = edited().window();
    let click = Input::Click { window, x: 0., y: 0., extend: false, clicks: 1 };
    let text = Input::Text("x".into());
    let drag = Input::Drag { window, x: 0., y: 0. };
    let press = Input::Press { window: Some(window), action: editor::Action::Command("newline") };
    let drop = Input::Drop { window: Some(window), paths: Vec::new() };
    let preedit = Input::Preedit(editor::Preedit { text: "か".into(), ..Default::default() });
    type Act = Box<dyn Fn(&mut Harness)>;
    let keys = ["x", "Enter", "Escape", "Left", "Backspace", "C-g"]
        .map(|key| -> Act { Box::new(move |h| _ = h.keys(key)) });
    let others = [click, text, drag, press, drop, preedit]
        .map(|input| -> Act { Box::new(move |h| _ = h.send(input.clone())) });
    for act in keys.into_iter().chain(others) {
        let mut h = edited();
        let count = h.editor.buffers().count();
        h.command(PLAY);
        h.elapse();
        act(&mut h);
        assert_eq!((h.state().as_str(), h.message()), ("ab\nc|", "Playback stopped"));
        assert_eq!(h.editor.buffers().count(), count);
        h.effects.clear();
        h.elapse();
        assert_eq!(h.state(), "ab\nc|", "止めた後は進まない");
    }
}

/// 落としたファイルは、捨てずに開く。
#[test]
fn a_dropped_file_ends_it_and_is_opened() {
    let mut h = edited();
    h.write("b.txt", "b");
    h.command(PLAY);
    let window = Some(h.window());
    let _ = h.send(Input::Drop { window, paths: vec![testkit::root().join("b.txt")] });
    assert_eq!(h.state(), "|b");
}

/// 修飾キーの付いたキーは、最新の本文に戻ってから働く。
#[test]
fn a_command_works_on_the_latest_text() {
    let mut h = edited();
    h.command(PLAY).keys("C-x C-s");
    assert_eq!(h.disk("test.txt"), "ab\nc");

    let mut h = edited();
    h.command(PLAY);
    h.execute("kill-whole-line", &[]);
    assert_eq!(h.text(), "ab\n");

    let mut h = edited();
    h.command(PLAY);
    h.elapse();
    h.command(PLAY);
    assert_eq!((shown(&h).as_str(), bottom(&h).as_str()), ("a", "Playback 0/3, 50 ms (any key stops it)"));
    h.keys("x");
    assert_eq!(h.state(), "ab\nc|", "写しは 1 つだけ");
}

/// 再生している間も、保存されるのは最新の本文。
#[test]
fn what_is_saved_meanwhile_is_the_latest_text() {
    let mut h = Harness::new("a|");
    h.type_text("b").command("newline").type_text("c").command(PLAY);
    h.elapse();
    assert_eq!((shown(&h).as_str(), h.disk("test.txt")), ("ab", "ab\nc"), "自動保存");
    assert_eq!(h.editor.call("undo", Vec::new(), &mut h.host), Outcome::Busy);
}

#[test]
fn a_prefix_argument_sets_the_interval() {
    for (keys, expected) in [
        ("C-u", 10),
        ("C-u C-u", 1),
        ("C-u C-u C-u", 1),
        ("C-u 1 2 0", 120),
        ("C-u 0", 1),
        ("C-u - 5", 1),
        ("C-u 5 0 0 0", 1000),
    ] {
        let mut h = edited();
        h.keys(keys).keys("M-x").type_text(PLAY).keys("Enter");
        assert_eq!(interval(&h), Some(Duration::from_millis(expected)), "{keys}");
    }
}

#[test]
fn without_edits_there_is_nothing_to_play() {
    let mut h = Harness::new("a|");
    h.command(PLAY);
    assert_eq!((h.message(), interval(&h)), ("No edits to play back", None));
}

/// 読み取り専用にした後でも見られ、読み取り専用のまま残る。
#[test]
fn a_read_only_buffer_can_be_watched() {
    let mut h = edited();
    h.keys("C-x C-q").command(PLAY);
    h.elapse();
    assert_eq!(shown(&h), "ab");
    h.keys("x").type_text("y");
    assert_eq!(h.text(), "ab\nc");
}

/// 写しは、タブにも一覧にも、使った順にも出ない。
#[test]
fn the_copy_is_not_one_of_the_buffers() {
    let mut h = Harness::with_settings(Settings { show_file_tabs: true, ..Settings::default() });
    h.open("one.txt", "1|");
    h.open("two.txt", "2|");
    h.type_text("x");
    let tabs = |h: &Harness| {
        let bar = h.frame().tabs.expect("tabs");
        bar.tabs.iter().map(|t| (t.title.clone(), t.is_shown)).collect::<Vec<_>>()
    };
    let (before, count) = (tabs(&h), h.editor.buffers().count());
    h.command(PLAY);
    assert_eq!((tabs(&h), h.editor.buffers().count()), (before, count));
    assert_eq!(h.frame().windows[0].mode_line.name, "two.txt");
    h.keys("x C-x b Enter");
    assert_eq!(h.text(), "1", "前に見ていたバッファ");
}

/// ほかのペインは、そのまま。
#[test]
fn another_pane_keeps_showing_the_latest_text() {
    let mut h = edited();
    h.keys("C-x 2").command(PLAY);
    let texts = |h: &Harness| h.frame().windows.iter().map(|w| w.rows.len()).collect::<Vec<_>>();
    assert_eq!(texts(&h), [1, 2]);
    h.keys("x");
    assert_eq!(texts(&h), [2, 2]);
}

/// ウィンドウを閉じるときも、最新の本文について尋ねる。
#[test]
fn closing_asks_about_the_latest_text() {
    let mut h = edited();
    h.command(PLAY);
    _ = h.send(Input::Host(editor::HostEvent::CloseRequested));
    assert!(h.editor.prompt().is_some_and(|(label, _)| label.contains("test.txt")));
    assert!(!h.has_quit());
}

/// 長い本文の、画面の中ほどに 3 回打ったもの。
fn long() -> Harness {
    let mut h = Harness::with_settings(Settings { auto_save: false, ..Settings::default() });
    let lines = "line\n".repeat(200);
    h.open("test.txt", &format!("{lines}|\n{lines}"));
    h.type_text("a b");
    h
}

fn top(h: &Harness) -> Option<(f64, f64)> {
    h.frame().windows[0].scroll
}

/// 見えている所の編集なら、始めても終えても、画面は動かない。
#[test]
fn the_screen_stays_when_the_edits_are_on_it() {
    let mut h = long();
    let before = top(&h);
    h.command(PLAY);
    assert_eq!(top(&h), before);
    h.elapse();
    assert_eq!(top(&h), before);
    h.keys("x");
    assert_eq!(top(&h), before);
}

/// 見ながら送っても、止まらない。離れた所を見ていれば引き戻さず、戻ればまた追う。
#[test]
fn scrolling_does_not_stop_it() {
    let mut h = long();
    let before = top(&h);
    h.command(PLAY);
    let window = h.window();
    _ = h.send(Input::Scroll { window, rows: 60. });
    let scrolled = top(&h);
    assert_ne!(scrolled, before);
    h.elapse();
    assert!(bottom(&h).starts_with("Playback 1/"), "{}", bottom(&h));
    assert_eq!(top(&h), scrolled);
    _ = h.send(Input::ScrollTo { window, progress: 0. });
    assert_ne!(top(&h), scrolled);
    h.keys("x");
    assert_eq!(top(&h), before, "元のペインは、見ていた所のまま");
}

/// 画面の外の編集は、見える所へ送って見せる。
#[test]
fn far_edits_are_shown() {
    let mut h = long();
    h.keys("M-<").command(PLAY);
    h.elapse();
    assert!(h.frame().windows[0].cursor.is_some());
}

/// 見出しは、元の本文のものを求め続ける。
#[test]
fn the_outline_stays_with_the_real_buffer() {
    let mut h = edited();
    h.keys("C-c o");
    let before = h.editor.outlined();
    h.command(PLAY);
    h.elapse();
    assert!(before.is_some());
    assert_eq!(h.editor.outlined(), before);
}

/// サイドバーから始めても、本文のペインで再生する。
#[test]
fn it_plays_in_the_text_pane() {
    let mut h = edited();
    h.keys("C-c u");
    assert!(h.frame().windows.iter().any(|w| w.is_panel && w.is_active));
    h.command(PLAY);
    assert_eq!(shown(&h), "a");
    h.keys("x");
    assert_eq!(shown(&h), "ab\nc");
}

/// マクロの中では、次のキーの前に最新の本文へ戻る。
#[test]
fn a_macro_goes_on_with_the_latest_text() {
    let mut h = edited();
    h.keys("C-x ( M-x").type_text(PLAY).keys("Enter C-a C-x )");
    assert_eq!(h.state(), "ab\n|c");
    h.keys("C-e C-x e");
    assert_eq!(h.state(), "ab\n|c");
}

/// 間に届いた失敗は、隠さず、終えた後も残す。
#[test]
fn a_failure_meanwhile_is_told_at_the_end() {
    let mut h = Harness::new("a|");
    h.type_text("b").command(PLAY);
    h.is_disk_full = true;
    h.elapse();
    assert!(bottom(&h).starts_with("Playback 1/1, 50 ms (any key stops it)  Not saved"), "{}", bottom(&h));
    h.keys("x");
    assert!(h.message().starts_with("Not saved"), "{}", h.message());
}

/// 裏で開いたファイルが同じペインに出たら、そこで終える。次の 1 打は、そのファイルに入る。
#[test]
fn a_file_that_takes_its_place_ends_it() {
    let mut h = edited();
    h.write("other.txt", "other");
    h.command(PLAY);
    assert!(bottom(&h).starts_with("Playback 0/3"));
    h.editor.open(root().join("other.txt"));
    h.settle();
    assert_eq!(shown(&h), "other");
    assert_eq!(bottom(&h), "Playback stopped", "終わりまで見せてはいない");
    h.type_text("x");
    assert_eq!(h.text(), "xother");
}

/// 止めるだけの入力は記録しない。打ち直すときは時間が進まず、残しておくと、次の 1 打が再生を止めるのに使われる。
#[test]
fn a_macro_does_not_lose_a_key() {
    let mut h = edited();
    h.keys("C-x (").keys("M-x").type_text(PLAY).keys("Enter");
    (0..4).for_each(|_| h.elapse());
    h.type_text("x").keys("C-x )");
    assert_eq!(h.text(), "ab\ncx");
    h.keys("C-x e");
    assert_eq!(h.text(), "ab\ncxx");

    let mut h = edited();
    h.keys("C-x ( M-x").type_text(PLAY).keys("Enter x C-x ) C-x e");
    assert_eq!(h.text(), "ab\nc", "止めるのに打った x は、打ち直さない");
}

/// ペインが見ているバッファは変わらない。題も印も、元のもの。
#[test]
fn the_pane_still_has_the_real_buffer() {
    let mut h = edited();
    let (title, id) = (h.editor.title(), h.editor.view().buffer);
    assert!(title.starts_with('●'));
    h.command(PLAY);
    h.elapse();
    assert_eq!((h.editor.title(), h.editor.view().buffer, h.text().as_str()), (title, id, "ab\nc"));
    let line = h.frame().windows[0].mode_line.clone();
    assert!(line.is_modified);
    assert_eq!((line.line, line.column), (1, Some(3)), "位置は、見せているもの");
}

/// 再生している間にほかから書き換わっても、見せているものは変わらず、終えればその本文になる。
#[test]
fn edits_from_outside_go_to_the_real_buffer() {
    let mut h = edited();
    h.command(PLAY);
    let buffer = h.editor.view().buffer;
    let seq = h.editor.buffer().log().seq();
    let edits = vec![(0..0, "# ".to_owned())];
    h.editor.apply_edits(editor::Edits { request: editor::Request(0), buffer, seq, edits }).expect("applied");
    assert_eq!(shown(&h), "a");
    h.keys("x");
    assert_eq!(h.text(), "# ab\nc");
}

/// 履歴の上限を減らした後でも、写しは初めから終わりまで進む。
#[test]
fn a_small_limit_does_not_shorten_the_playback() {
    let mut h = edited();
    h.editor.configure(Settings { max_undo: 1, ..h.editor.settings().clone() });
    h.command(PLAY);
    for (n, expected) in ["a", "ab", "ab\n", "ab\nc"].into_iter().enumerate() {
        assert_eq!(shown(&h), expected);
        assert!(bottom(&h).contains(&format!("{n}/3")), "{}", bottom(&h));
        h.elapse();
    }
}

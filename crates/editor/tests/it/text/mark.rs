//! 元: elecxzy `core/Buffer.test.ts` (mark)、`core/Register.test.ts`

use editor::{Effect, HostEvent, Input};
use testkit::{Harness, check};

#[test]
fn setting_and_dropping_the_mark() {
    let mut h = Harness::new("a|bc");
    assert_eq!(h.keys("C-Space").message(), "Mark set");
    assert_eq!(h.keys("C-f").state(), "a¦b|c");
    assert_eq!(h.keys("C-g").message(), "Quit");
    assert_eq!(h.state(), "ab|c");
    h.keys("C-Space C-Space");
    assert_eq!((h.state().as_str(), h.message()), ("ab|c", "Mark deactivated"));
}

#[test]
fn popping_returns_to_earlier_marks() {
    let mut h = Harness::new("|abcdef");
    h.keys("C-Space C-g C-f C-f C-Space C-g C-e C-u C-Space");
    assert_eq!(h.state(), "|abcdef");
    let mut h = Harness::new("|a");
    assert_eq!(h.keys("C-u C-Space").message(), "Mark ring empty");
}

/// 前置引数の要らない名前。1 つのキーに割り当てられる。
#[test]
fn popping_has_a_command_of_its_own() {
    let mut h = Harness::new("|abcdef");
    h.keys("C-Space C-g C-f C-f C-Space C-g C-e C-Space C-g").command("pop-mark-command");
    assert_eq!(h.state(), "ab|cdef");
    h.command("pop-mark-command");
    assert_eq!(h.state(), "|abcdef");
    let mut h = Harness::new("|a");
    h.command("pop-mark-command");
    assert_eq!(h.message(), "Mark ring empty");
}

#[test]
fn exchanging_and_selecting_all() {
    check("a¦bc|d", "C-x C-x", "a|bc¦d");
    check("a|b", "C-x h", "|ab¦");
}

#[test]
fn shifted_arrows_select() {
    check("a|bcd", "S-ArrowRight S-ArrowRight", "a¦bc|d");
    // 選択は、Shift なしの矢印では消えない
    check("a|bcd", "S-ArrowRight ArrowRight", "a¦bc|d");
    check("ab|", "S-Backspace", "a|");
}

#[test]
fn the_mark_follows_edits_before_it() {
    check("ab|c", "C-Space C-g C-a x C-x C-x", "x¦ab|c");
}

#[test]
fn registers() {
    let mut h = Harness::new("¦ab|c");
    h.keys("C-x r s a C-e C-x r i a");
    assert_eq!(h.text(), "abcab");
    h.keys("M-< C-f C-x r Space p M-> C-x r j p");
    assert_eq!(h.state(), "a|bcab");
    assert_eq!(h.keys("C-x r i z").message(), "Register z is empty");
    assert_eq!(h.keys("C-x r i p").message(), "Register does not contain text");
    assert_eq!(h.keys("C-x r j a").message(), "Register does not contain a position or a layout");
}

#[test]
fn counting() {
    let mut h = Harness::new("¦foo bar\nbaz|");
    assert_eq!(h.keys("M-=").message(), "Region has 2 lines, 3 words, and 11 characters.");
    let mut h = Harness::new("a|あ");
    assert_eq!(h.keys("C-x =").message(), "Char: あ (U+3042) point=2 of 2");
}

// --- マウス。元: elecxzy の範囲選択 (EditorView) ---

struct Mouse<'h>(&'h mut Harness);

impl Mouse<'_> {
    fn press(&mut self, x: f32, y: f32, clicks: usize) -> &mut Self {
        let window = self.0.window();
        let _ = self.0.send(Input::Click { window, x, y, extend: false, clicks });
        self
    }

    fn drag(&mut self, x: f32, y: f32) -> &mut Self {
        let window = self.0.window();
        let _ = self.0.send(Input::Drag { window, x, y });
        self
    }

    fn state(&self) -> String {
        self.0.state()
    }
}

#[test]
fn a_shaking_click_selects_nothing() {
    let mut h = Harness::new("|abc def");
    assert_eq!(Mouse(&mut h).press(3.0, 0.5, 1).drag(3.1, 0.5).state(), "ab|c def");
    h.keys("C-f x");
    assert_eq!(h.state(), "abcx| def", "動いた後の文字が、選択を置き換えない");
}

/// 押した所に出ている文字は、離すまで動かない。動くと、震えただけで離れた文字まで選び、次の 1 字で消える。
#[test]
fn what_is_under_the_pointer_stays_until_it_is_released() {
    let long = "0123456789".repeat(60);
    // 横に送られた行の左を押す、上の端で半分だけ見えている行を押す、別の行を押す
    for (text, keys, (x, y)) in [
        (format!("{long}|"), "", (5.3, 0.5)),
        (format!("{long}|\n{long}"), "", (5.3, 1.5)),
        (format!("|{}", "abcdefgh\n".repeat(99)), "", (4.3, 22.8)),
    ] {
        let mut h = Harness::new(&text);
        h.keys(if keys.is_empty() { "C-f" } else { keys });
        let window = h.window();
        let _ = h.send(Input::Scroll { window, rows: 0.5 });
        let mut mouse = Mouse(&mut h);
        mouse.press(x, y, 1);
        let pressed = mouse.state();
        for d in [0.1, 0., -0.1] {
            assert_eq!(mouse.drag(x + d, y).state(), pressed, "{x} {y} {d}");
        }
        let _ = h.send(Input::Release);
        assert!(!h.editor.view().is_mark_active());
    }
    // 右の端まで引いても、中にいる間は走らない
    let mut h = Harness::new(&format!("|{long}"));
    let edge = h.frame().windows[0].rect.width - 1.5;
    let mut mouse = Mouse(&mut h);
    mouse.press(5.0, 0.5, 1).drag(edge, 0.5);
    let dragged = mouse.state();
    assert_eq!(mouse.drag(edge, 0.5).drag(edge, 0.5).state(), dragged);
    // 離せば、カーソルを追う
    let mut h = Harness::new(&format!("|{}", "x\n".repeat(99)));
    let window = h.window();
    let _ = h.send(Input::Scroll { window, rows: 0.5 });
    let top = |h: &Harness| h.frame().windows[0].rows[0].line;
    let before = h.frame().windows[0].hidden;
    Mouse(&mut h).press(0.0, 0.1, 1);
    assert_eq!((top(&h), h.frame().windows[0].hidden), (0, before));
    let _ = h.send(Input::Release);
    assert_eq!(h.frame().windows[0].hidden, 0.);
}

/// 押した所が前と同じ位置でも、`C-n` の桁は押した所から数え直す。
#[test]
fn a_click_sets_the_column_to_keep() {
    let mut h = Harness::new("abcdef|\nab\nabcdef");
    h.keys("C-n");
    Mouse(&mut h).press(3.0, 1.5, 1);
    assert_eq!(h.keys("C-n").state(), "abcdef\nab\nab|cdef");
}

#[test]
fn dragging_selects_by_the_unit_of_the_click() {
    let mut h = Harness::new("|abc def ghi\nxyz\n");
    assert_eq!(Mouse(&mut h).press(2.0, 0.5, 1).drag(6.0, 0.5).state(), "a¦bc d|ef ghi\nxyz\n");
    assert_eq!(Mouse(&mut h).drag(2.0, 0.5).state(), "a|bc def ghi\nxyz\n", "戻せば選択が無くなる");
    // 単語
    assert_eq!(Mouse(&mut h).press(6.0, 0.5, 2).drag(6.1, 0.5).state(), "abc ¦def| ghi\nxyz\n");
    assert_eq!(Mouse(&mut h).drag(10.0, 0.5).state(), "abc ¦def ghi|\nxyz\n");
    assert_eq!(Mouse(&mut h).drag(2.0, 0.5).state(), "|abc def¦ ghi\nxyz\n");
    // 行
    assert_eq!(Mouse(&mut h).press(6.0, 1.5, 3).drag(6.1, 0.5).state(), "|abc def ghi\nxyz\n¦");
}

#[test]
fn dragging_below_the_pane_scrolls() {
    let mut h = Harness::new(&format!("|{}", "x\n".repeat(100)));
    let mut mouse = Mouse(&mut h);
    mouse.press(1.0, 0.5, 1);
    for _ in 0..5 {
        mouse.drag(1.0, 27.);
    }
    let w = h.frame().windows.remove(0);
    assert!(w.rows[0].line > 5 && w.cursor.is_some());
}

/// ペインの外で止めている間も、離すまで選択と画面が動き続ける。
#[test]
fn holding_still_outside_the_pane_keeps_scrolling() {
    let first = |h: &Harness| h.frame().windows[0].rows[0].line;
    let timers = |h: &Harness| h.effects.iter().filter(|e| matches!(e, Effect::Timer { .. })).count();
    let mut h = Harness::new(&format!("|{}", "x\n".repeat(200)));
    h.elapse();
    let idle = timers(&h);
    Mouse(&mut h).press(1.0, 0.5, 1).drag(1.0, 3.5);
    assert_eq!(timers(&h), idle, "ペインの中では、時計を動かさない");
    Mouse(&mut h).drag(1.0, 27.);
    let mut last = first(&h);
    for _ in 0..5 {
        h.elapse();
        assert!(first(&h) > last, "{last}");
        last = first(&h);
    }
    let w = h.frame().windows.remove(0);
    assert!(w.cursor.is_some() && h.state().starts_with("¦x\n"));
    // 上へも
    Mouse(&mut h).drag(1.0, -3.);
    h.elapse();
    h.elapse();
    assert!(first(&h) < last);
    // 離すと止まる
    last = first(&h);
    let _ = h.send(Input::Release);
    h.elapse();
    h.elapse();
    assert_eq!((first(&h), timers(&h)), (last, idle));
}

#[test]
fn a_drag_that_ended_unseen_or_reached_the_end_rests() {
    let long = format!("|{}", "x\n".repeat(40));
    let timers = |h: &Harness| h.effects.iter().filter(|e| matches!(e, Effect::Timer { .. })).count();
    let ends: [fn(&mut Harness); 3] = [
        |h| _ = h.send(Input::Host(HostEvent::Activated(false))),
        |h| _ = h.type_text("a"),
        |h| (0..60).for_each(|_| h.elapse()),
    ];
    for end in ends {
        let mut h = Harness::new(&long);
        h.elapse();
        let idle = timers(&h);
        Mouse(&mut h).press(1.0, 0.5, 1).drag(1.0, 27.);
        assert_eq!(timers(&h), idle + 1);
        let of = |e: &Effect| if let Effect::Timer { request, .. } = e { Some(*request) } else { None };
        let tick = h.effects.iter().filter_map(of).next_back().expect("a clock");
        end(&mut h);
        assert!(!h.effects.iter().any(|e| of(e) == Some(tick)), "鳴るのを待たずに止める");
        h.elapse();
        assert_eq!(timers(&h), idle);
    }
}

#[test]
fn a_position_register_moves_with_the_text() {
    let mut h = Harness::new("abc|def");
    h.keys("C-x r SPC a M-<").type_text("12").keys("M-> C-x r j a");
    assert_eq!(h.state(), "12abc|def");
}

/// 元: elecxzy `hooks/useRegion.dom.test.ts`
#[test]
fn the_region_grows_and_shrinks() {
    let mut h = Harness::new("f(a, b|c)");
    h.keys("C-=");
    assert_eq!(h.state(), "f(a, ¦bc|)");
    h.keys("C-= C-=");
    assert_eq!(h.state(), "f¦(a, bc)|");
    h.keys("C-- C-=");
    assert_eq!(h.state(), "f(¦a, bc|)");
    h.keys("C-- C-= C-- C-=");
    assert_eq!(h.state(), "f(a, b|c)");
    h.keys("C-u 2 C-=");
    assert_eq!(h.state(), "f(¦a, bc|)");
}

#[test]
fn another_command_forgets_the_smaller_regions() {
    let mut h = Harness::new("(a b|c)");
    h.keys("C-= C-= C-w C-- C-=");
    assert_eq!(h.state(), "(|)");
}

/// 編集しない本文でも、探すたびに位置の控えが増え続けない。使っているものは、残る。
#[test]
fn positions_no_longer_used_are_forgotten_without_an_edit() {
    let mut h = Harness::new("a |b a b a b");
    h.keys("C-x r Space x");
    for _ in 0..500 {
        h.keys("C-s b C-s C-s Enter M-<");
    }
    assert!(h.editor.buffer().tracked_positions() < 100, "{}", h.editor.buffer().tracked_positions());
    h.type_text("zz").keys("M-> C-x r j x");
    assert_eq!(h.editor.view().cursor(), 4, "使っている位置は、編集に付いて動く");
}

#[test]
fn the_whole_buffer_is_counted_whatever_is_selected() {
    let mut h = Harness::new("one ¦two|\nthree four\n");
    h.command("count-words-region");
    let region = h.message().to_owned();
    h.command("count-words-buffer");
    assert_ne!(h.message(), region);
    assert!(h.message().contains("2 lines, 4 words, and 19 characters"), "{}", h.message());
}

/// 折り返さない長い行は、右の端の外へ引くと、横へ送られる。元: elecxzy `test/e2e/mouse.test.mjs`
#[test]
fn dragging_past_the_right_edge_scrolls_sideways() {
    let mut h = Harness::new(&format!("|{}", "0123456789".repeat(100)));
    Mouse(&mut h).press(1.0, 0.5, 1);
    let mut last = 0;
    for _ in 0..5 {
        Mouse(&mut h).drag(82., 0.5);
        h.elapse();
        let now = h.editor.view().cursor();
        assert!(now > last, "{last}");
        last = now;
    }
    let w = h.frame().windows.remove(0);
    assert!(last > 100 && w.cursor.is_some(), "{last}");
}

#[test]
fn old_marks_are_forgotten_beyond_the_limit() {
    let mut h = Harness::new("|0123456789012345678901234567890");
    for _ in 0..20 {
        h.keys("C-Space C-g C-f");
    }
    let places: Vec<_> = (0..20).map(|_| h.command("pop-mark-command").editor.view().cursor()).collect();
    assert_eq!(places[..16], (3..19).rev().collect::<Vec<_>>());
    assert!(places[16..].iter().all(|at| *at == 3), "{places:?}");
}

/// 途中のキー、数、検索は、本文を押せば終わる。問いは終わらず、本文も動かない。
#[test]
fn a_click_ends_what_was_started() {
    for keys in ["C-g", "C-s", "C-x", "C-u 3", "C-'", "M-x"] {
        for (extend, after) in [(false, "abcdef\nabcx|def"), (true, "abx|def")] {
            let mut h = Harness::new("ab|cdef\nabcdef");
            h.keys(keys);
            let window = h.window();
            let _ = h.send(Input::Click { window, x: 4.0, y: 1.5, extend, clicks: 1 });
            let _ = h.send(Input::Release);
            h.type_text("x");
            let after = if ["M-x", "C-'"].contains(&keys) { "ab|cdef\nabcdef" } else { after };
            assert_eq!(h.state(), after, "{keys} {extend}");
        }
    }
}

/// 改行などの名前は、一覧の行を崩し、次に起動したときに残らない。
#[test]
fn a_register_is_named_by_a_visible_letter() {
    let mut h = Harness::new("a|b");
    for name in ["\n", "\t", "\u{1}"] {
        h.execute("point-to-register", &[name]);
        assert_eq!(h.message(), "Type a visible character to name the register", "{name:?}");
    }
    h.execute("point-to-register", &["あ"]);
    assert_eq!(h.message(), "Saved to register あ");
}

/// 広げている途中の範囲は、後で戻りたい所ではない。
#[test]
fn growing_the_region_does_not_bury_the_marks() {
    let mut h = Harness::new("|z f(a, bc)");
    h.keys("C-SPC C-g C-e C-b C-b C-= C-= C-= C-g C-u C-SPC");
    assert_eq!(h.state(), "|z f(a, bc)");
}

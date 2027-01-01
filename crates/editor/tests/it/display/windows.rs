//! 元: elecxzy `hooks/useLayout.dom.test.ts`、`core/WindowConfigRing.test.ts`

use editor::{Axis, Content, Input, Layout, Rect, WindowId};
use proptest::prelude::*;
use settings::Settings;
use testkit::{Harness, SIZES};

fn shape(h: &Harness) -> String {
    fn show(l: &Layout) -> String {
        match &l.content {
            Content::Window(id) => id.0.to_string(),
            Content::Split(axis, children) => {
                let inner: Vec<_> = children.iter().map(show).collect();
                format!("{}({})", if *axis == Axis::Row { "row" } else { "col" }, inner.join(" "))
            }
        }
    }
    show(h.editor.windows().layout())
}

fn after(keys: &str) -> Harness {
    let mut h = Harness::new("a|b");
    h.keys(keys);
    h
}

#[test]
fn splitting_and_closing() {
    assert_eq!(shape(&after("C-x 3 C-x 2")), "row(col(0 2) 1)");
    assert_eq!(shape(&after("C-x 3 C-x 2 C-x 0")), "row(2 1)");
    assert_eq!(shape(&after("C-x 3 C-x 2 C-x 1")), "0");
    assert_eq!(after("C-x 0").message(), "Attempt to delete the sole window");
}

#[test]
fn going_around() {
    let mut h = after("C-x 3 C-x 2 C-x o");
    assert_eq!(h.window(), WindowId(2));
    h.keys("M-o M-o");
    assert_eq!(h.window(), WindowId(0));
    h.keys("C-u - 1 C-x o");
    assert_eq!(h.window(), WindowId(1));
}

#[test]
fn each_window_has_its_own_cursor_and_follows_edits() {
    let mut h = Harness::new("ab|cd");
    h.keys("C-x 3 C-a x");
    assert_eq!(h.state(), "x|abcd");
    h.keys("C-x o");
    assert_eq!(h.state(), "xab|cd");
}

#[test]
fn rearranging() {
    assert_eq!(shape(&after("C-x 3 C-x 2 C-x w t")), "col(row(0 2) 1)");
    assert_eq!(shape(&after("C-x 3 C-x 2 C-x w f")), "row(1 col(0 2))");
    assert_eq!(shape(&after("C-x 3 C-x 2 C-x w v")), "row(col(2 0) 1)");
    assert_eq!(shape(&after("C-x 3 C-x w r ArrowRight")), "col(0 1)");
    assert_eq!(shape(&after("C-x 2 C-x w r ArrowRight")), "row(1 0)");
    assert_eq!(shape(&after("C-x 3 C-x 2 C-x w r ArrowRight C-x w r ArrowLeft")), "row(col(0 2) 1)");
}

#[test]
fn resizing_stops_before_vanishing() {
    let mut h = after("C-x 3");
    let width = |h: &Harness| h.frame().windows[0].rect.width;
    let before = width(&h);
    h.keys("C-x }");
    assert!(width(&h) > before);
    h.keys("C-u 9 9 C-x }");
    let rects = h.frame().windows;
    assert!(rects[1].rect.width > 0.);
    assert_eq!(h.keys("C-x }").message(), "Cannot resize this window");
    h.keys("C-x +");
    assert_eq!(width(&h), before);
    assert_eq!(h.keys("C-x ^").message(), "Cannot resize this window");
}

#[test]
fn winner_goes_back_and_forth() {
    let mut h = after("C-x 3 C-x 2 C-x 1 C-c ArrowLeft");
    assert_eq!(shape(&h), "row(col(0 2) 1)");
    h.keys("C-c ArrowLeft C-c ArrowLeft");
    assert_eq!(shape(&h), "0");
    h.keys("C-c ArrowRight C-c ArrowRight");
    assert_eq!(shape(&h), "row(col(0 2) 1)");
}

#[test]
fn repeated_resizing_is_one_step_back() {
    let mut h = after("C-x 3");
    let before = h.frame().windows[0].rect;
    h.keys("C-x } C-x } C-x } C-c ArrowLeft");
    assert_eq!((shape(&h).as_str(), h.frame().windows[0].rect), ("row(0 1)", before));
}

#[test]
fn moving_the_cursor_is_not_a_layout_change() {
    let mut h = after("C-x 3 C-f C-x o C-a C-c ArrowLeft");
    assert_eq!(shape(&h), "0");
    assert_eq!(
        h.keys("C-c ArrowLeft C-c ArrowLeft C-c ArrowLeft").message(),
        "No further window configuration"
    );
}

#[test]
fn a_killed_buffer_does_not_come_back() {
    let mut h = Harness::new("1|");
    h.open("two.txt", "2|");
    h.keys("C-x 3 C-x b Enter C-x k Enter C-c ArrowLeft C-c ArrowLeft");
    assert!(h.frame().windows.iter().all(|w| w.mode_line.name != "test.txt"));
}

#[test]
fn rects_fill_the_area() {
    let h = after("C-x 3 C-x 2 C-x o C-x 3");
    let area = Rect { x: 0., y: 0., width: 100., height: 40. };
    let rects = h.editor.windows().rects(area, 0.);
    let sum: f32 = rects.iter().map(|(_, r)| r.width * r.height).sum();
    assert_eq!(rects.len(), 4);
    assert!((sum - 4000.).abs() < 1.);
}

/// 1 つのコマンドが本文のあちこちを変えても、ほかのペインは同じ所を見続ける。
#[test]
fn edits_all_over_the_buffer_keep_the_other_pane_in_place() {
    let text: String = (0..300).map(|i| format!("ab {i}  \n")).collect();
    for command in ["replace-string-buffer", "delete-trailing-whitespace"] {
        let mut h = Harness::new(&format!("|{text}"));
        h.keys("C-x 2 M-g g 1 5 0 Enter C-e C-l C-x o");
        let seen = |h: &Harness| {
            let w = &h.frame().windows[0];
            (w.rows[0].line, w.cursor.map(|c| w.rows[c.row].line))
        };
        let before = seen(&h);
        h.keys("M-x").type_text(command).keys("Enter");
        if command.starts_with("replace") {
            h.type_text("ab").keys("Enter").type_text("long").keys("Enter");
        }
        assert_ne!(h.text(), text, "{command}");
        assert_eq!(seen(&h), before, "{command}");
        h.keys("C-/");
        assert_eq!((h.text(), seen(&h)), (text.clone(), before), "{command}");
    }
}

/// 表示していないビューも、長く離れている間に位置を失わない。
#[test]
fn a_view_left_behind_follows_many_edits() {
    let mut h = Harness::new("aaa\nb|bb");
    h.keys("C-x 2");
    h.open("other.txt", "|");
    h.keys("C-x o M-<");
    for _ in 0..2500 {
        h.keys("x");
    }
    h.keys("C-x o C-x b Enter");
    assert_eq!(h.editor.buffer().text().line_col(h.editor.view().cursor()).line, 1);
}

#[test]
fn buffers_move_around_and_the_active_pane_follows() {
    let mut h = Harness::new("a|");
    h.open("b.txt", "b");
    h.keys("C-x 3 C-x b Enter");
    let shown = |h: &Harness| {
        let w = h.editor.windows();
        w.ids()
            .iter()
            .map(|id| {
                h.editor
                    .buffers()
                    .find(|(b, _)| *b == w.view(*id).expect("view").buffer)
                    .expect("buffer")
                    .1
                    .name
                    .clone()
            })
            .collect::<Vec<_>>()
    };
    let (before, active) = (shown(&h), h.editor.buffer().name.clone());
    h.keys("C-x w o ArrowRight");
    assert_eq!(shown(&h), [before[1].clone(), before[0].clone()]);
    assert_eq!(h.editor.buffer().name, active);
    h.command("winner-undo");
    assert_eq!(shown(&h), before);
    h.keys("C-x 1 C-x w o ArrowLeft");
    assert_eq!(h.message(), "Only one window");
}

/// 画面の構成の写しも編集に付いて行く。後でまとめて追うと、編集の記録が先に捨てられている。
#[test]
fn winner_undo_comes_back_to_the_same_text_after_many_edits() {
    let mut h = Harness::new(&format!("{}|here\n", "x\n".repeat(50)));
    h.keys("C-x 2 C-x 1 M-<");
    for _ in 0..constants::text::CHANGE_LOG_MAX_ENTRIES + 10 {
        h.type_text("a").keys("C-b");
    }
    h.command("winner-undo");
    let views: Vec<_> = h.editor.windows().ids().into_iter().collect();
    assert_eq!(views.len(), 2);
    h.keys("C-x o");
    let state = h.state();
    let other = h.keys("C-x o").state();
    assert!(state.contains("|here") || other.contains("|here"), "{}", &state[..40]);
}

/// `C-x 4` は、今のペインの中身を変えずに、隣で見せる。
#[test]
fn the_other_pane_shows_what_is_asked() {
    let mut h = Harness::new("|test");
    h.write("b.txt", "bee");
    h.keys("C-x 4 f C-a C-k").type_text(&editor_path("b.txt")).keys("Enter");
    let names = |h: &Harness| {
        let mut names: Vec<_> = h.frame().windows.iter().map(|w| w.mode_line.name.clone()).collect();
        names.sort();
        names
    };
    assert_eq!((names(&h), h.text().as_str()), (vec!["b.txt".to_owned(), "test.txt".into()], "bee"));
    h.keys("C-x 4 b").type_text("test.txt").keys("Enter");
    assert_eq!((names(&h), h.text().as_str()), (vec!["b.txt".to_owned(), "test.txt".into()], "test"));
    h.keys("C-x b").type_text("b.txt").keys("Enter C-x 4 0");
    assert_eq!(names(&h), ["test.txt"], "バッファもペインも閉じる");
    assert!(h.editor.buffers().all(|(_, b)| b.name != "b.txt"));
}

#[test]
fn a_pane_grows_and_shrinks_by_the_same_step() {
    for (split, shrink, grow) in [("C-x 2", "C-x -", "C-x ^"), ("C-x 3", "C-x {", "C-x }")] {
        let mut h = Harness::new("|");
        h.keys(split);
        let size = |h: &Harness| {
            let frame = h.frame();
            let here = frame.windows.iter().find(|w| w.id == h.window()).expect("pane").body;
            here.width * here.height
        };
        let before = size(&h);
        h.keys(shrink);
        assert!(size(&h) < before, "{shrink}");
        h.keys(grow);
        assert!((size(&h) - before).abs() < 1., "{grow}");
    }
}

fn editor_path(name: &str) -> String {
    testkit::root().join(name).to_string_lossy().into_owned()
}

/// 1 つのペインを分けるときの向き。頼まれた `C-x 2` と `C-x 3` には、設定が効かない。
#[test]
fn an_automatic_split_can_follow_the_longer_edge() {
    const OTHER: &str = "switch-to-buffer-other-window";
    let split = |is_on: bool, (width, height): (f32, f32), command: &str| {
        let mut h = Harness::with_settings(Settings { split_longest: is_on, ..Settings::default() });
        h.open("a.txt", "|");
        let _ = h.send(Input::Resize { width, height, line_height: 1., sizes: SIZES });
        if command == OTHER {
            h.execute(command, &["*scratch*"])
        } else {
            h.command(command)
        };
        shape(&h)
    };
    let (wide, tall) = ((200., 50.), (50., 200.));
    assert_eq!([split(false, wide, OTHER), split(false, tall, OTHER)], ["row(0 1)", "row(0 1)"]);
    assert_eq!([split(true, wide, OTHER), split(true, tall, OTHER)], ["row(0 1)", "col(0 1)"]);
    assert_eq!(split(true, wide, "list-buffers"), "row(0 1)", "ふだんは上下に分けるもの");
    assert_eq!(split(false, wide, "list-buffers"), "col(0 1)");
    assert_eq!(split(true, tall, "split-window-right"), "row(0 1)");
    assert_eq!(split(true, wide, "split-window-below"), "col(0 1)");
}

/// 広さがどう変わっても、カーソルの見えていたペインは、どれも見失わない。離れた所を読んでいたペインは、引き戻さない。
#[test]
fn no_pane_loses_its_cursor_when_its_size_changes() {
    type Change = fn(&mut Harness);
    let resize = |h: &mut Harness, height: f32, line_height: f32| {
        let _ = h.send(Input::Resize { width: 80., height, line_height, sizes: SIZES });
    };
    let changes: [(&str, Change); 9] = [
        ("低くする", |h| {
            _ = h.send(Input::Resize { width: 80., height: 12., line_height: 1., sizes: SIZES })
        }),
        ("文字を大きく", |h| {
            _ = h.send(Input::Resize { width: 80., height: 40., line_height: 3., sizes: SIZES })
        }),
        ("幅を狭く", |h| {
            _ = h.send(Input::Resize { width: 30., height: 40., line_height: 1., sizes: SIZES })
        }),
        ("折り返しを替える", |h| _ = h.command("toggle-line-wrapping")),
        ("行番号", |h| _ = h.command("toggle-line-numbers")),
        ("分ける", |h| _ = h.keys("C-x 2")),
        ("隣を広げる", |h| _ = h.keys("C-u 1 2 C-x ^")),
        ("隣のカーソルのまま並べる", |h| _ = h.keys("C-x 3")),
        ("サイドバー", |h| _ = h.command("toggle-undo-sidebar")),
    ];
    let line = "word ".repeat(12);
    for is_wrapping in [false, true] {
        for (name, change) in &changes {
            for is_away in [false, true] {
                let settings = Settings { line_wrapping: is_wrapping, ..Settings::default() };
                let mut h = Harness::with_settings(settings);
                h.open("a.txt", &format!("|{}", format!("{line}\n").repeat(200)));
                resize(&mut h, 40., 1.);
                h.keys("C-x 2 C-x o M-> C-x o");
                // どちらのペインのカーソルも、下の端に置く
                let windows = h.editor.windows().ids();
                for _ in &windows {
                    h.keys("M-< C-v C-u - 1 C-l C-x o");
                }
                let was: Vec<_> = h.frame().windows.iter().map(|w| w.cursor.is_some()).collect();
                assert_eq!(was, [true, true], "{name}");
                if is_away {
                    for window in &windows {
                        let _ = h.send(Input::Scroll { window: *window, rows: 80. });
                    }
                }
                let tops: Vec<_> = h.frame().windows.iter().map(|w| (w.id, w.rows[0].line)).collect();
                change(&mut h);
                let active = h.editor.windows().focus();
                let frame = h.frame();
                for (id, top) in tops {
                    let w = frame.windows.iter().find(|w| w.id == id).expect("window");
                    if !is_away {
                        assert!(w.cursor.is_some(), "{name} {is_wrapping} {id:?}");
                    } else if id != active {
                        assert!(
                            w.cursor.is_none() && w.rows[0].line.abs_diff(top) < 3,
                            "{name} {is_wrapping}"
                        );
                    }
                }
            }
        }
    }
}

/// 向きを変えて戻すと、元の形になる。
#[test]
fn turning_back_restores_the_shape() {
    let begun = "C-x 3 C-x 2 C-x o C-x 2";
    let before = shape(&after(begun));
    for keys in ["C-x w f C-x w f", "C-x w v C-x w v", "C-x w t C-x w t"] {
        assert_eq!(shape(&after(&format!("{begun} {keys}"))), before, "{keys}");
    }
}

/// 戻した配置では、閉じたペインのカーソルも元の所にある。
#[test]
fn undoing_a_close_restores_the_cursor() {
    let mut h = Harness::new("one\ntwo\nthree|");
    h.keys("C-x 3 C-a C-p C-x 0");
    assert_eq!(h.state(), "one\ntwo\nthree|");
    h.keys("C-c ArrowLeft");
    assert_eq!(h.state(), "one\n|two\nthree");
}

proptest! {
    /// でたらめに並べ替えても、木は壊れず、選んだペインが必ずあり、画面を過不足なく埋める。
    /// 戻し切ってからやり直すと、同じ配置になる。
    #[test]
    fn any_rearrangement_keeps_the_tree_sound(picked in prop::collection::vec(0..14usize, 1..30)) {
        const KEYS: [&str; 14] = [
            "C-x 2", "C-x 3", "C-x 0", "C-x 1", "C-x o", "C-x w t", "C-x w f", "C-x w v", "C-x ^", "C-x }",
            "C-x +", "C-x w r ArrowRight", "C-x w r ArrowLeft", "C-u - C-x o",
        ];
        fn is_sound(layout: &Layout) -> bool {
            match &layout.content {
                Content::Window(_) => true,
                Content::Split(_, children) => children.len() > 1 && children.iter().all(is_sound),
            }
        }
        let mut h = Harness::new("a|b");
        for n in picked {
            h.keys(KEYS[n]);
            let windows = h.editor.windows();
            prop_assert!(is_sound(windows.layout()));
            prop_assert!(windows.ids().contains(&h.window()));
            let area = Rect { x: 0., y: 0., width: 400., height: 300. };
            let covered: f32 = windows.rects(area, 0.).iter().map(|(_, r)| r.width * r.height).sum();
            prop_assert!((covered - area.width * area.height).abs() < 1., "{covered}");
        }
        let last = shape(&h);
        let mut steps = 0;
        while h.keys("C-c ArrowLeft").message() != "No further window configuration" {
            steps += 1;
            prop_assert!(steps < 100);
        }
        prop_assert_eq!(shape(&h), "0");
        for _ in 0..steps {
            h.keys("C-c ArrowRight");
        }
        prop_assert_eq!(shape(&h), last);
    }
}

/// 戻した後に新しく分ければ、やり直す先は無い。
#[test]
fn a_new_layout_forgets_what_was_undone() {
    let mut h = after("C-x 2 C-x 3 C-c ArrowLeft C-x 3 C-c ArrowRight");
    assert_eq!(h.message(), "No further window configuration to redo");
    h.keys("C-x 0");
    assert_eq!(h.frame().windows.len(), 2);
}

/// 閉じたら、並びで次のペインへ移る。最後を閉じれば、初めへ回る。
#[test]
fn closing_moves_to_the_next_pane() {
    let ids = |h: &Harness| h.frame().windows.iter().map(|w| (w.id, w.is_active)).collect::<Vec<_>>();
    for (closed, kept) in
        [(0, [(1, true), (2, false)]), (1, [(0, false), (2, true)]), (2, [(0, true), (1, false)])]
    {
        let mut h = after("C-x 2 C-x 3");
        (0..closed).for_each(|_| _ = h.keys("C-x o"));
        let before = ids(&h);
        assert!(before[closed].1);
        h.keys("C-x 0");
        assert_eq!(ids(&h), kept.map(|(at, is_active)| (before[at].0, is_active)), "{closed}");
    }
}

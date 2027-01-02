//! モードライン、題、いちばん下の行。元: elecxzy `utils/{modeLine,cursorInfoUtils,clockTick}.test.ts`

use constants::display::SELECTION_COUNT_BYTES;
use editor::{
    Action, Bottom, BufferKind, Effect, HostEvent, Input, ModeLine, Notice, Outside, Segment, Selected, Tone,
    WindowFrame, drop_segments,
};
use git::Head;
use settings::{ImeIndicator, Settings};
use testkit::Harness;

fn window(h: &Harness) -> WindowFrame {
    h.frame().windows.remove(0)
}

fn mode_line(h: &Harness) -> ModeLine {
    window(h).mode_line
}

/// 出ている文字を、左右それぞれつないだもの。
fn shown(m: &ModeLine) -> [String; 2] {
    m.segments().map(|side| {
        let joined = |(i, s): (usize, Segment)| if i == 0 { s.text } else { s.joint.to_owned() + &s.text };
        side.into_iter().enumerate().map(joined).collect()
    })
}

#[test]
fn what_an_ordinary_file_shows() {
    let mut h = Harness::new("あ|");
    let m = ModeLine { dir: "dir/".into(), ..mode_line(&h) };
    assert_eq!(shown(&m), ["-- dir/test.txt", "UTF-8:LF | Text | L:1 C:3"]);
    h.type_text("x");
    assert!(shown(&mode_line(&h))[0].starts_with("● "));
    h.command("read-only-mode");
    let m = ModeLine { dir: "dir/".into(), ..mode_line(&h) };
    assert_eq!(shown(&m)[0], "● %dir/test.txt%");
    let m = ModeLine { name: "*Occur*".into(), dir: String::new(), ..m };
    assert_eq!(shown(&m)[0], "● %Occur%");
}

/// 狭いと、無くても困らないものから順に消える。間の文字は、前が消えたものが引き継ぐ。
#[test]
fn what_is_dropped_first() {
    let full = ModeLine {
        branch: Some("main".into()),
        clock: Some("12:00".into()),
        selected: Some(Selected { lines: 1, chars: Some(3) }),
        dir: "dir/".into(),
        ..mode_line(&Harness::new("|"))
    };
    let narrow = |m: &ModeLine, rank: u8| {
        m.segments().map(|mut side| {
            drop_segments(&mut side, rank);
            let joined =
                |(i, s): (usize, Segment)| if i == 0 { s.text } else { s.joint.to_owned() + &s.text };
            side.into_iter().enumerate().map(joined).collect::<String>()
        })
    };
    let expected = [
        (8, "-- dir/test.txt", "UTF-8:LF | Text | main | L:1 C:1 (3 chars) | 12:00"),
        (7, "-- test.txt", "UTF-8:LF | Text | main | L:1 C:1 (3 chars) | 12:00"),
        (6, "-- test.txt", "UTF-8:LF | Text | main | L:1 C:1 (3 chars)"),
        (5, "-- test.txt", "Text | main | L:1 C:1 (3 chars)"),
        (4, "-- test.txt", "Text | main | L:1 C:1"),
        (3, "-- test.txt", "Text | L:1 C:1"),
        (2, "-- test.txt", "L:1 C:1"),
        (1, "-- test.txt", ""),
    ];
    for (rank, left, right) in expected {
        assert_eq!(narrow(&full, rank), [left, right], "{rank}");
    }
    let read_only = ModeLine { is_read_only: true, ..full };
    assert_eq!(narrow(&read_only, 8)[0], "-- %dir/test.txt%");
    assert_eq!(narrow(&read_only, 7)[0], "-- %test.txt%");
}

/// elecxzy と同じ並び。
#[test]
fn everything_at_once() {
    let m = ModeLine {
        branch: Some("main".into()),
        is_overwrite: true,
        wrap: Some("Wrap"),
        input_method: Some("あ".into()),
        clock: Some("12:00".into()),
        selected: Some(Selected { lines: 1, chars: Some(3) }),
        outside: Outside::Changed,
        dir: String::new(),
        ..mode_line(&Harness::new("|"))
    };
    let right = "UTF-8:LF | Text | main | Ovwrt | Wrap | あ | L:1 C:1 (3 chars) | 12:00";
    assert_eq!(shown(&m), ["-- test.txt  [Disk]", right]);
}

#[test]
fn every_part_that_can_be_pressed_runs_a_command() {
    let h = Harness::new("");
    for outside in [Outside::Same, Outside::Changed, Outside::Gone] {
        for (pinned, wrap) in [(None, "Word"), (None, "Wrap"), (Some(true), ""), (Some(false), "")] {
            let m = ModeLine {
                is_panel: pinned.is_some(),
                pinned,
                wrap: Some(wrap),
                outside,
                is_overwrite: true,
                is_recording: true,
                branch: Some("main".into()),
                input_method: Some("あ".into()),
                clock: Some("12:00".into()),
                ..ModeLine::default()
            };
            for segment in m.segments().into_iter().flatten() {
                if let Some(Action::Command(name)) = segment.action {
                    assert!(h.editor.commands().get(name).is_some(), "{}: {name}", segment.text);
                }
            }
        }
    }
}

#[test]
fn states_that_need_attention_stand_out() {
    let m = ModeLine { outside: Outside::Changed, is_recording: true, ..ModeLine::default() };
    let badges = m.segments().into_iter().flatten().filter(|s| s.tone == Tone::Badge);
    let badges: Vec<_> = badges.map(|s| (s.text, s.rank)).collect();
    assert_eq!(badges, [("[REC]".into(), 0), ("[Disk]".into(), 0)], "狭くても省かない");
}

/// 急ぐものは狭くても残し、ほかは省く。
#[test]
fn what_happens_elsewhere_is_marked() {
    for (is_vital, kept) in [(true, 1), (false, 0)] {
        let notice = Notice { command: "about", text: "X asks".into(), is_vital, is_spoken: true };
        let m = ModeLine { notice: Some(notice), ..ModeLine::default() };
        let segments = || m.segments().into_iter().flatten().filter(|s| s.text == "[X asks]");
        let shown: Vec<_> = segments().map(|s| (s.tone, s.action)).collect();
        assert_eq!(shown, [(Tone::Badge, Some(Action::Command("about")))]);
        assert_eq!(segments().filter(|s| s.rank == 0).count(), kept);
    }
}

#[test]
fn pressing_rec_keeps_every_recorded_key() {
    let mut h = Harness::new("|");
    h.keys("C-x (").type_text("ab");
    assert!(mode_line(&h).is_recording);
    let window = Some(h.window());
    let _ = h.send(Input::Press { window, action: Action::Command("end-kbd-macro") });
    assert!(!mode_line(&h).is_recording);
    h.keys("C-x e");
    assert_eq!(h.text(), "abab");
}

#[test]
fn the_selection_is_counted() {
    let selected = |h: &Harness| mode_line(h).selected.map(|s| s.to_string()).unwrap_or_default();
    assert_eq!(selected(&Harness::new("¦あいう|")), "(3 chars)");
    assert_eq!(selected(&Harness::new("¦a|b")), "(1 char)");
    assert_eq!(selected(&Harness::new("a¦b\nc\nd|e")), "(3 lines, 5 chars)");
    assert_eq!(selected(&Harness::new("a|b")), "");
    let long = Harness::new(&format!("¦{}|", "a".repeat(SELECTION_COUNT_BYTES + 1)));
    assert_eq!(mode_line(&long).selected, Some(Selected { lines: 1, chars: None }), "多ければ数えない");
    assert_eq!(selected(&long), "(1 line)");
}

#[test]
fn the_branch_of_the_file() {
    let mut h = Harness::default();
    h.head = Some(Head::Branch("main".into()));
    h.open("a.txt", "|");
    assert_eq!(mode_line(&h).branch.as_deref(), Some("main"));
    h.head = Some(Head::Detached("abc1234".into()));
    h.keys("C-f");
    assert_eq!(mode_line(&h).branch.as_deref(), Some("main"), "打つたびには調べない");
    let _ = h.send(Input::Host(HostEvent::Activated(true)));
    assert_eq!(mode_line(&h).branch.as_deref(), Some("HEAD@abc1234"), "戻ってきたら調べ直す");
    h.command("toggle-show-git-branch");
    assert_eq!(mode_line(&h).branch, None);
}

#[test]
fn the_clock_moves_only_while_shown() {
    let timers = |h: &Harness| h.effects.iter().filter(|e| matches!(e, Effect::Timer { .. })).count();
    let mut h = Harness::new("|");
    assert_eq!((mode_line(&h).clock, timers(&h)), (None, 0));
    h.command("display-datetime-mode");
    assert_eq!(mode_line(&h).clock.as_deref(), Some("2026/03/04 05:06"));
    let wait = h.effects.iter().find_map(|e| match e {
        Effect::Timer { after, .. } => Some(after.as_secs()),
        _ => None,
    });
    assert_eq!((wait, timers(&h)), (Some(53), 1), "次の分の変わり目まで");
    h.host.now.minute = 7;
    h.elapse();
    assert_eq!((mode_line(&h).clock.as_deref(), timers(&h)), (Some("2026/03/04 05:07"), 1));
    h.execute("set-display-datetime-format", &["HH:mm:ss"]);
    assert_eq!(mode_line(&h).clock.as_deref(), Some("05:07:07"));
    h.command("display-datetime-mode");
    h.elapse();
    assert_eq!((mode_line(&h).clock, timers(&h)), (None, 0));
}

/// 秒まで出すとき、1 秒ずつ待つと、遅れがたまって 1 秒飛ぶ。
#[test]
fn the_clock_wakes_at_the_turn_of_the_second() {
    let mut h = Harness::new("|");
    h.host.now.millisecond = 300;
    let wait = |h: &Harness| {
        let timer =
            |e: &Effect| if let Effect::Timer { after, .. } = e { Some(after.as_millis()) } else { None };
        h.effects.iter().find_map(timer)
    };
    h.command("display-datetime-mode");
    assert_eq!(wait(&h), Some(52_700));
    h.execute("set-display-datetime-format", &["HH:mm:ss"]);
    h.command("display-datetime-mode").command("display-datetime-mode");
    h.effects.retain(|e| !matches!(e, Effect::Timer { .. }));
    h.command("display-datetime-mode").command("display-datetime-mode");
    assert_eq!(wait(&h), Some(700));
}

#[test]
fn the_input_method() {
    let mut h = Harness::new("|");
    h.keys("C-x 2");
    let _ = h.send(Input::Host(HostEvent::InputMethod(Some("あ".into()))));
    let shown: Vec<_> = h.frame().windows.into_iter().map(|w| w.mode_line.input_method.is_some()).collect();
    assert_eq!(shown, [true, false], "打っているペインにだけ出す");
}

#[test]
fn the_input_method_is_shown_as_asked() {
    let shown = |setting: ImeIndicator, state: Option<&str>| {
        let settings = Settings { ime_indicator: setting, ..Settings::default() };
        let mut h = Harness::with_settings(settings);
        let _ = h.send(Input::Host(HostEvent::InputMethod(state.map(str::to_owned))));
        mode_line(&h).input_method
    };
    let (on, off) = (Some("あ".to_owned()), Some("A".to_owned()));
    assert_eq!([shown(ImeIndicator::Auto, Some("あ")), shown(ImeIndicator::Auto, None)], [on.clone(), None]);
    assert_eq!([shown(ImeIndicator::On, Some("あ")), shown(ImeIndicator::On, None)], [on, off]);
    assert_eq!([shown(ImeIndicator::Off, Some("あ")), shown(ImeIndicator::Off, None)], [None, None]);
}

#[test]
fn the_title_names_the_file_even_from_a_panel() {
    let mut h = Harness::default();
    assert_eq!(h.editor.title(), "*scratch*");
    let sep = std::path::MAIN_SEPARATOR;
    h.open(&["home", "src", "a.txt"].join(&sep.to_string()), "|");
    assert_eq!(h.editor.title(), format!("a.txt - ~{sep}src"));
    h.type_text("x").keys("C-c y");
    assert_eq!(h.editor.buffer().kind, BufferKind::Panel);
    assert_eq!(h.editor.title(), format!("● a.txt - ~{sep}src"));
}

#[test]
fn the_folder_is_shown_from_the_home() {
    let mut h = Harness::default();
    let sep = std::path::MAIN_SEPARATOR.to_string();
    let mut dir = |parts: &[&str]| {
        h.open(&parts.join(&sep), "|");
        mode_line(&h).dir
    };
    assert_eq!(dir(&["home", "a", "x"]), ["~", "a", ""].join(&sep));
    assert_eq!(dir(&["home", "a", "b", "c", "y"]), ["~", "a", "b", "c", ""].join(&sep));
}

/// 本文は端から離れて始まり、下の行とはすき間なく並ぶ。
#[test]
fn text_starts_away_from_the_edge() {
    let settings = Settings { line_numbers: true, ..Settings::default() };
    for h in [Harness::new("|a"), Harness::with_settings(settings)] {
        let (f, w) = (h.frame(), window(&h));
        assert!(f.margin > 0. && w.gutter >= f.margin);
        assert_eq!(f.bottom_rect.y, w.rect.y + w.rect.height, "すき間も重なりも無い");
        assert!(w.body.height < w.rect.height);
    }
}

#[test]
fn a_long_answer_scrolls_with_the_cursor() {
    let mut h = Harness::new("|");
    h.keys("M-x");
    let input = |h: &Harness| match h.frame().bottom {
        Bottom::Prompt { label, input, cursor, .. } => (label.len() as f32, input.scroll_x, cursor as f32),
        Bottom::Echo(echo) => panic!("{echo}"),
    };
    assert_eq!(input(&h).1, 0.);
    h.type_text(&"x".repeat(300));
    let (label, scroll, cursor) = input(&h);
    let (f, x) = (h.frame(), label + cursor - scroll);
    assert!(x > label && f.bottom_margin + x < f.bottom_rect.width, "{x}");
    h.keys("C-a");
    assert_eq!(input(&h).1, 0.);
}

/// 入力欄をちょうど埋めても、カーソルの 1 桁は、件数や知らせにかぶらず欄の中に残る。
#[test]
fn the_cursor_keeps_a_column_at_the_end_of_the_field() {
    for command in ["M-x", "C-x C-f"] {
        let mut h = Harness::new("|");
        h.keys(command);
        for _ in 0..300 {
            h.type_text("x");
            let f = h.frame();
            let Bottom::Prompt { label, input, cursor, notice, count, .. } = f.bottom else {
                panic!("a prompt")
            };
            let x = f.bottom_margin + (label.len() + cursor) as f32 - input.scroll_x;
            let count = if count.is_empty() { 0 } else { count.len() + 2 };
            let end = f.bottom_rect.width - f.bottom_margin - count as f32;
            assert!(x + 1. <= end, "{command} {cursor}: {x} {end} {notice:?}");
        }
    }
}

/// ミニバッファの字の幅は本文と違う。本文の幅で送りを決めると、カーソルが端の外に出る。
#[test]
fn a_long_answer_is_measured_in_the_font_of_the_minibuffer() {
    let mut h = Harness::new("|");
    h.host.has_wide_bands = true;
    h.keys("M-x");
    for length in [10, 25, 60] {
        h.type_text(&"x".repeat(length));
        let f = h.frame();
        let Bottom::Prompt { label, input, cursor, .. } = f.bottom else { panic!("a prompt") };
        let x = f.bottom_margin + (label.len() + cursor) as f32 * 2. - input.scroll_x;
        assert!(x > f.bottom_margin + label.len() as f32 * 2. && x < f.bottom_rect.width, "{length}: {x}");
    }
}

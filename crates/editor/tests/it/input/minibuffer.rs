//! 元: elecxzy `utils/{minibufferCandidateUtils,commandFilter,minibufferEditUtils}.test.ts`、`hooks/useMinibuffer.dom.test.ts`

use editor::{Bottom, Effect, Input, Pick, Popup, common_prefix, filter_candidates, resolve_candidate};
use testkit::{Harness, SIZES, root};

const COMMANDS: &[&str] = &["find-file", "find-file-read-only", "kill-buffer", "write-file"];

fn popup(h: &Harness) -> Popup {
    match h.frame().bottom {
        Bottom::Prompt { popup, .. } => *popup,
        Bottom::Echo(e) => panic!("not prompting: {e}"),
    }
}

fn input(h: &Harness) -> String {
    h.editor.prompt().expect("prompt").1
}

#[test]
fn filtering_by_words_in_any_order() {
    let f = |s| filter_candidates(COMMANDS.iter().copied(), s);
    assert_eq!(f(""), COMMANDS);
    assert_eq!(f("file fi"), ["find-file", "find-file-read-only", "write-file"]);
    assert_eq!(f("FILE write"), ["write-file"]);
    assert_eq!(filter_candidates(["abc-x", "x-abc"], "x"), ["x-abc", "abc-x"]);
    assert_eq!(f("zzz"), [""; 0]);
}

#[test]
fn completing_the_common_part() {
    assert_eq!(common_prefix(&["find-file", "find-file-read-only"], "fi").as_deref(), Some("find-file"));
    assert_eq!(common_prefix(&["find-file", "find-file-read-only"], "find-file"), None);
    assert_eq!(common_prefix(&["Desktop", "Documents"], "d"), None);
    assert_eq!(common_prefix(&["日本語", "日本酒"], "日").as_deref(), Some("日本"));
    assert_eq!(common_prefix(&["only"], "x").as_deref(), Some("only"));
    assert_eq!(common_prefix(&[], "x"), None);
}

#[test]
fn deciding_on_one_candidate() {
    let r = |s| resolve_candidate(COMMANDS.iter().copied(), s);
    assert_eq!(r("find-file"), Ok("find-file"), "ちょうど同じ名前なら、より長い候補があってもそれ");
    assert_eq!(r("kill"), Ok("kill-buffer"));
    assert_eq!(r("file"), Err("[Not unique]"));
    assert_eq!(r("zzz"), Err("[No match]"));
}

#[test]
fn running_a_command_by_name() {
    let mut h = Harness::new("ab|c");
    h.keys("M-x").type_text("beg buf").keys("Enter");
    assert_eq!(h.state(), "|abc");
    // 受け付けられなければ、開いたまま理由を出す
    h.keys("M-x").type_text("zzz").keys("Enter");
    assert!(matches!(h.frame().bottom, Bottom::Prompt { notice: Some(n), .. } if n == "[No match]"));
    h.keys("C-g");
    assert_eq!((h.message(), h.editor.prompt()), ("Quit", None));
}

#[test]
fn an_argument_passes_through_m_x() {
    let mut h = Harness::new("|abcdef");
    h.keys("C-u 3 M-x").type_text("forward-char").keys("Enter");
    assert_eq!(h.state(), "abc|def");
}

#[test]
fn editing_commands_work_in_the_field() {
    let mut h = Harness::new("|x");
    h.keys("M-x").type_text("foo bar").keys("M-Backspace");
    assert_eq!(input(&h), "foo ");
    h.keys("C-a C-k C-y C-y");
    assert_eq!(input(&h), "foo foo ");
    h.keys("C-/");
    assert_eq!(input(&h), "foo ");
    h.keys("C-x 2");
    assert_eq!(h.frame().windows.len(), 1, "画面の分割はミニバッファでは使えない");
    assert_eq!(h.text(), "x");
}

#[test]
fn choosing_with_the_arrows() {
    let mut h = Harness::new("ab|");
    h.keys("M-x").type_text("beginning-of").keys("C-n");
    assert_eq!(popup(&h).items, ["beginning-of-buffer", "beginning-of-line"]);
    assert_eq!(popup(&h).selected, Some(0));
    h.keys("C-n C-n");
    assert_eq!(popup(&h).selected, Some(0));
    h.keys("C-p Enter");
    assert_eq!(h.state(), "|ab");
}

#[test]
fn tab_completes_then_cycles() {
    let mut h = Harness::new("|");
    h.keys("M-x").type_text("beginn").keys("Tab");
    assert_eq!(input(&h), "beginning-of-");
    h.keys("Tab Tab");
    assert_eq!(popup(&h).selected, Some(1));
}

#[test]
fn history() {
    let mut h = Harness::new("|a\nb\nc");
    h.keys("M-g g 2 Enter M-g g 3 Enter M-g g M-p");
    assert_eq!(input(&h), "3");
    h.keys("M-p");
    assert_eq!(input(&h), "2");
    h.keys("M-n Enter");
    assert_eq!(h.state(), "a\nb\n|c");
}

/// 履歴を見て回っても、打ちかけは失われない。
#[test]
fn what_was_typed_comes_back() {
    let mut h = Harness::new("|a\nb\nc");
    h.keys("M-g g 2 Enter M-g g 3 Enter M-g g 1 0 M-p M-p M-n M-n");
    assert_eq!(input(&h), "10");
    h.keys("M-n");
    assert_eq!(h.message(), "End of history; no next item");
}

#[test]
fn walking_through_folders() {
    let mut h = Harness::new("|");
    h.write("sub/one.txt", "1");
    h.write("sub/two.txt", "2");
    h.keys("C-x C-f").type_text("su").keys("Tab");
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(input(&h), format!("{}{sep}sub{sep}", root().display()));
    assert_eq!(popup(&h).items, ["one.txt", "two.txt"]);
    h.keys("C-n C-n Enter");
    assert_eq!(h.text(), "2");
}

#[test]
fn a_network_path_is_not_listed_on_its_own() {
    let mut h = Harness::new("|");
    h.keys("C-x C-f C-a C-k");
    h.hold = true;
    h.type_text(r"\\server\share\x");
    assert!(h.held.iter().all(|e| !format!("{e:?}").contains("server")), "{:?}", h.held);
}

#[test]
fn commands_are_offered_with_what_they_do() {
    let mut h = Harness::new("|a");
    h.keys("M-x");
    h.type_text("save-buffer");
    let p = popup(&h);
    let at = p.items.iter().position(|item| item == "save-buffer").expect("save-buffer");
    assert_eq!(p.notes.len(), p.items.len());
    assert_eq!(p.notes[at], ["Save the current buffer", "C-x C-s"]);
}

/// 何かの途中でも、それを終わらせずに日本語入力を切り替えられる。
#[test]
fn the_input_method_is_switched_without_ending_what_is_going_on() {
    let toggles = |h: &Harness| h.effects.iter().filter(|e| matches!(e, Effect::ToggleInputMethod)).count();
    for key in ["C-\\", "C-¥"] {
        let mut h = Harness::new("ab|c");
        h.keys("C-x C-f").type_text("x").keys(key).type_text("y");
        assert!(input(&h).ends_with("xy"), "{:?}", h.editor.prompt());
        assert_eq!((toggles(&h), h.message()), (1, ""));
    }
    let mut h = Harness::new("|abc abd");
    h.keys("C-s").type_text("ab").keys("C-\\").type_text("d");
    assert_eq!(h.state(), "abc abd|", "検索の続き");
    assert_eq!(toggles(&h), 1);
    h.keys("Enter M-< M-%").type_text("a").keys("Enter").type_text("x").keys("Enter C-\\ y y");
    assert_eq!((h.text().as_str(), toggles(&h)), ("xbc xbd", 2));
}

/// コマンドの名前に日本語は無いので、入れたままでも、そのまま打てる。
#[test]
fn names_of_commands_are_typed_without_conversion() {
    for command in ["execute-extended-command", "where-is"] {
        let mut h = Harness::new("|");
        h.command(command);
        assert!(!h.editor.accepts_text(), "{command}");
        h.type_text("kill-l");
        assert_eq!(input(&h), "kill-l");
    }
    let mut h = Harness::new("|");
    assert!(h.keys("C-x C-f").editor.accepts_text());
}

#[test]
fn candidates_are_turned_by_the_page() {
    let mut h = Harness::new("|");
    let at = |h: &Harness| match h.frame().bottom {
        Bottom::Prompt { popup, .. } => popup.selected.map(|s| popup.items[s].clone()),
        Bottom::Echo(e) => panic!("not prompting: {e}"),
    };
    h.keys("M-x");
    let first = popup(&h).items;
    h.keys("C-v");
    let second = popup(&h).items;
    assert!(!first.iter().any(|i| second.contains(i)), "{second:?}");
    assert_eq!(at(&h).as_ref(), second.first());
    h.keys("M-v");
    assert_eq!((popup(&h).items, at(&h).as_ref()), (first.clone(), first.first()));
    h.keys("PageUp");
    assert_eq!(at(&h).as_ref(), first.first(), "端では止まる");
    h.keys("C-x C-f C-g").keys("M-x").type_text("zzz").keys("C-v");
    assert_eq!(at(&h), None);
}

fn pick(h: &mut Harness, pick: Pick) {
    let _ = h.send(Input::Candidate(pick));
}

fn count(h: &Harness) -> String {
    let Bottom::Prompt { count, .. } = h.frame().bottom else { panic!("prompt") };
    count
}

/// 候補は、指すだけで選ばれ、押せば確定する。元: elecxzy `components/Minibuffer.dom.test.ts`
#[test]
fn candidates_are_chosen_by_the_mouse() {
    let mut h = Harness::new("a\nb|");
    h.keys("M-x").type_text("beginning-of-");
    assert_eq!(count(&h), "-/2");
    pick(&mut h, Pick::Point(1));
    assert_eq!((popup(&h).selected, count(&h).as_str()), (Some(1), "2/2"));
    pick(&mut h, Pick::Accept(9));
    assert_eq!(popup(&h).selected, Some(1), "もう無い候補は、選ばない");
    pick(&mut h, Pick::Accept(0));
    assert_eq!(h.state(), "|a\nb");
    pick(&mut h, Pick::Accept(0));
    assert_eq!(h.state(), "|a\nb", "問いが無ければ、何もしない");
}

#[test]
fn the_wheel_turns_the_page() {
    let mut h = Harness::new("|");
    h.keys("M-x");
    let first = popup(&h).items;
    pick(&mut h, Pick::Turn(1));
    let second = popup(&h);
    assert!(second.items != first && second.selected == Some(0), "{second:?}");
    pick(&mut h, Pick::Turn(-1));
    assert_eq!(popup(&h).items, first);
}

/// 低いウィンドウでは、入る分だけを 1 画面にする。送っても飛ばさず、指しても並びが動かない。
#[test]
fn a_low_window_shows_the_candidates_that_fit() {
    let mut h = Harness::new("|");
    let _ = h.send(Input::Resize { width: 80., height: 6.5, line_height: 1., sizes: SIZES });
    h.keys("M-x");
    let mut seen = Vec::new();
    for page in 0..4 {
        let shown = popup(&h);
        assert_eq!((shown.items.len(), shown.first), (5, page * 5));
        for n in (0..5).rev() {
            pick(&mut h, Pick::Point(shown.first + n));
            assert_eq!(popup(&h), Popup { selected: Some(n), ..shown.clone() }, "指した所は、そのまま");
        }
        seen.extend(shown.items);
        pick(&mut h, Pick::Turn(1));
    }
    let _ = h.send(Input::Resize { width: 80., height: 25., line_height: 1., sizes: SIZES });
    pick(&mut h, Pick::Point(0));
    assert_eq!(popup(&h).items, seen[..12], "どれも飛ばしていない");
}

/// マクロには、番号では残せない。残せないことを、その場で言う。
#[test]
fn a_macro_does_not_take_the_mouse() {
    let mut h = Harness::new("a\nb|");
    h.keys("C-x ( M-x").type_text("beginning-of-");
    pick(&mut h, Pick::Accept(1));
    let Bottom::Prompt { notice, .. } = h.frame().bottom else { panic!("prompt") };
    assert_eq!(notice.as_deref(), Some("Choose with the keys while recording a macro"));
    h.keys("C-g C-x )");
    assert_eq!(h.state(), "a\nb|");
}

/// 長い問いでも、打つ所が残る。
#[test]
fn a_long_question_leaves_room_for_the_answer() {
    let mut h = Harness::new("|");
    h.open(&"n".repeat(200), "|x");
    h.type_text("y");
    h.keys("C-x k Enter");
    let Bottom::Prompt { label, .. } = h.frame().bottom else { panic!("prompt") };
    assert!(label.ends_with('…') && (60..=71).contains(&label.chars().count()), "{label}");
}

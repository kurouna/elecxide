//! 元: elecxzy `utils/{minibufferCandidateUtils,commandFilter,minibufferEditUtils}.test.ts`、`hooks/useMinibuffer.dom.test.ts`

use editor::{Bottom, Popup, common_prefix, filter_candidates, resolve_candidate};
use testkit::{Harness, root};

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

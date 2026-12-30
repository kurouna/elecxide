//! elecxzy のマクロは undo の履歴から作るので、ここは新しく書いた。

use settings::Settings;
use testkit::Harness;

#[test]
fn recording_and_repeating() {
    let mut h = Harness::new("|a\nb\nc\nd");
    h.keys("C-x (").type_text("- ").keys("C-n C-a C-x )");
    assert_eq!(h.message(), "Keyboard macro defined");
    h.keys("C-u 3 C-x e");
    assert_eq!(h.text(), "- a\n- b\n- c\n- d");
    h.keys("C-/");
    assert_eq!(h.text(), "- a\nb\nc\nd", "再生した分は 1 回で戻る");
}

#[test]
fn searches_prompts_and_arguments_are_replayed() {
    let mut h = Harness::new("|k=1\nk=2\nk=3");
    h.keys("C-x ( C-s = Enter C-u 2 x M-x").type_text("beginning-of-line").keys("Enter C-n C-x ) C-x e");
    assert_eq!(h.text(), "k=xx1\nk=xx2\nk=3");
}

#[test]
fn ending_through_m_x_is_not_recorded() {
    let mut h = Harness::new("|");
    h.keys("C-x ( a M-x").type_text("end-kbd-macro").keys("Enter C-x e");
    assert_eq!(h.text(), "aa");
}

#[test]
fn an_error_stops_the_repetition() {
    let mut h = Harness::new("|a a b");
    h.keys("C-x ( M-z a C-x ) C-u 9 9 C-x e");
    assert_eq!((h.text().as_str(), h.message()), (" b", "Search failed: \"a\""));
}

#[test]
fn files_opened_in_a_macro_are_waited_for() {
    let mut h = Harness::new("|");
    h.write("log.txt", "");
    h.keys("C-x ( C-x C-f").type_text("log.txt").keys("Enter x C-x )");
    h.hold = true;
    h.keys("C-x k Enter y C-x e");
    h.held.retain(|e| matches!(e, editor::Effect::Open { .. }));
    h.reply();
    assert_eq!((h.editor.buffer().name.as_str(), h.text().as_str()), ("log.txt", "x"));
}

#[test]
fn mistakes_are_reported() {
    let mut h = Harness::new("|");
    assert_eq!(h.keys("C-x e").message(), "No keyboard macro has been defined");
    assert_eq!(h.keys("C-x )").message(), "Not defining a keyboard macro");
    assert_eq!(h.keys("C-x ( C-x )").message(), "Ignoring an empty keyboard macro");
    assert_eq!(h.keys("C-x ( a C-x e").message(), "Cannot run a macro while defining one");
    assert_eq!(h.keys("C-g C-x )").message(), "Not defining a keyboard macro");
}

#[test]
fn a_macro_that_doubles_the_text_stops() {
    let mut h = Harness::new("|x");
    h.keys("C-x ( C-x h M-w M-> C-y C-x ) C-u 9 9 9 9 C-x e");
    assert_eq!(h.message(), "Macro stopped: it added over 67108864 bytes");
    h.keys("C-/");
    assert_eq!(h.text(), "xx", "途中までの分は 1 回で戻る");
}

/// 記録中の `C-x e` は断るが、打鍵としては残る。
#[test]
fn a_macro_does_not_call_itself() {
    let mut h = Harness::new("|");
    h.keys("C-x ( a C-x e C-x ) C-u 3 C-x e");
    assert_eq!((h.text().as_str(), h.message()), ("aa", "A keyboard macro cannot run itself"));
}

#[test]
fn a_long_macro_is_undone_at_once() {
    let mut h = Harness::new("|");
    h.editor.configure(Settings { max_undo: 10, ..h.editor.settings().clone() });
    h.keys("C-x ( a Enter C-x ) C-u 2 0 C-x e");
    assert_eq!(h.text().len(), 42);
    h.keys("C-/");
    assert_eq!(h.text(), "a\n");
}

/// どのバッファを編集しても、再生した分は、それぞれ 1 回で戻る。
#[test]
fn a_macro_over_two_buffers_is_undone_at_once_in_each() {
    let mut h = Harness::new("|");
    h.open("b.txt", "|");
    let hop = |h: &mut Harness, name: &str| _ = h.keys("C-x b").type_text(name).keys("Enter");
    h.keys("C-x (").type_text("(b ");
    hop(&mut h, "test.txt");
    h.type_text("(a ");
    hop(&mut h, "b.txt");
    h.keys("C-x ) C-u 2 C-x e");
    assert_eq!(h.text(), "(b (b (b ");
    h.keys("C-/");
    assert_eq!(h.text(), "(b ");
    hop(&mut h, "test.txt");
    assert_eq!(h.text(), "(a (a (a ");
    h.keys("C-/");
    assert_eq!(h.text(), "(a ");
}

/// ファイルを開くのを待つ間にやめても、そこまでの分は 1 回で戻る。
#[test]
fn a_macro_given_up_while_opening_is_undone_at_once() {
    let mut h = Harness::new("|");
    h.write("b.txt", "");
    h.keys("C-x (").type_text("a (b) c").keys("C-x C-f").type_text("b.txt").keys("Enter C-x )");
    h.keys("C-x k b . t x t Enter C-e");
    h.hold = true;
    h.keys("C-x e");
    assert_eq!((h.text().as_str(), h.editor.is_opening()), ("a (b) ca (b) c", true));
    h.editor.cancel_opening();
    h.hold = false;
    h.keys("C-/");
    assert_eq!(h.text(), "a (b) c");
    h.keys("C-u 2 C-x e");
    assert!(!h.message().contains("cannot run itself"), "再生は終わっている");
}

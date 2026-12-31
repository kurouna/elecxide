//! OS の画面でファイルを選ぶ。

use editor::{Effect, FileDialog, Reply, Request};
use testkit::{Harness, root};

/// 出してもらった画面を 1 つ取り出す。
fn asked(h: &mut Harness) -> (Request, FileDialog) {
    let at = h.effects.iter().position(|e| matches!(e, Effect::Choose(..))).expect("a dialog");
    let Effect::Choose(request, choice) = h.effects.remove(at) else { unreachable!() };
    (request, choice)
}

fn choose(h: &mut Harness, request: Request, name: &str) {
    h.answer_to(request, Reply::Chosen(Ok(Some(root().join(name)))), true);
}

#[test]
fn a_chosen_file_is_opened() {
    let mut h = Harness::new("a|");
    h.write("other.txt", "o");
    h.keys("C-x M-f");
    let (request, choice) = asked(&mut h);
    assert_eq!(choice, FileDialog::Open { dir: root() });
    choose(&mut h, request, "other.txt");
    assert_eq!((h.editor.buffer().name.as_str(), h.text().as_str()), ("other.txt", "o"));
}

#[test]
fn closing_the_dialog_changes_nothing() {
    let mut h = Harness::new("a|");
    for keys in ["C-x M-f", "C-x M-w"] {
        h.keys(keys);
        let (request, _) = asked(&mut h);
        h.answer_to(request, Reply::Chosen(Ok(None)), true);
        assert_eq!((h.state().as_str(), h.message()), ("a|", ""));
    }
}

#[test]
fn a_chosen_name_is_written_even_if_it_exists() {
    let mut h = Harness::new("a|");
    h.write("other.txt", "o");
    h.type_text("b").keys("C-x M-w");
    let (request, choice) = asked(&mut h);
    assert_eq!(choice, FileDialog::Save { dir: root(), name: "test.txt".into() });
    choose(&mut h, request, "other.txt");
    assert_eq!((h.disk("other.txt"), h.editor.buffer().name.as_str()), ("ab", "other.txt"));
    assert_eq!(h.disk("test.txt"), "a");
}

#[test]
fn the_buffer_is_the_one_asked_about() {
    let mut h = Harness::new("a|");
    h.keys("C-x M-w");
    let (request, _) = asked(&mut h);
    h.open("other.txt", "o|");
    choose(&mut h, request, "new.txt");
    assert_eq!((h.disk("new.txt"), h.editor.buffer().name.as_str()), ("a", "other.txt"));
}

#[test]
fn a_buffer_closed_meanwhile_is_not_written() {
    let mut h = Harness::new("a|");
    h.keys("C-x M-w");
    let (request, _) = asked(&mut h);
    h.keys("C-x k Enter");
    choose(&mut h, request, "new.txt");
    assert_eq!(h.disk("new.txt"), "(none)");
}

#[test]
fn only_one_dialog_at_a_time() {
    let mut h = Harness::new("a|");
    h.keys("C-x M-f");
    let (request, _) = asked(&mut h);
    h.keys("C-x M-w");
    assert_eq!(h.message(), "A file dialog is already open");
    h.answer_to(request, Reply::Chosen(Err("no desktop".into())), true);
    assert_eq!(h.message(), "Cannot show the file dialog: no desktop");
    h.keys("C-x M-w");
    asked(&mut h);
}

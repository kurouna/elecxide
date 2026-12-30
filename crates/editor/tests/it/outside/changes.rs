//! 外での変更と、自動保存。元: elecxzy `hooks/{useExternalRevert,useAutoSave}.test.ts`

use std::time::Duration;

use editor::{Effect, HostEvent, Input, Outside, Reply};
use settings::Settings;
use testkit::{Harness, root};

fn touch(h: &mut Harness) {
    let _ = h.send(Input::Host(HostEvent::Touched));
}

fn outside(h: &Harness) -> Outside {
    h.editor.buffer().outside
}

fn watched(h: &Harness) -> Vec<std::path::PathBuf> {
    let last = h.effects.iter().rev().find_map(|e| match e {
        Effect::Watch(dirs) => Some(dirs.clone()),
        _ => None,
    });
    last.unwrap_or_default()
}

#[test]
fn an_unedited_file_is_read_again() {
    let mut h = Harness::new("one\nt|wo\nthree");
    h.write("test.txt", "zero\none\ntwo\nthree");
    touch(&mut h);
    assert_eq!(h.state(), "zero\none\nt|wo\nthree", "カーソルは同じ文字の前");
    assert!(!h.editor.buffer().is_modified());
    assert_eq!(h.message(), "Reloaded test.txt: it changed on disk");
    h.keys("C-/");
    assert_eq!(h.text(), "one\ntwo\nthree", "undo で戻れる");
}

#[test]
fn an_edited_file_is_only_marked() {
    let mut h = Harness::new("a|");
    h.type_text("b");
    h.write("test.txt", "other");
    touch(&mut h);
    assert_eq!((h.text().as_str(), outside(&h)), ("ab", Outside::Changed));
    assert!(h.message().starts_with("test.txt changed on disk"));
    h.keys("C-a");
    touch(&mut h);
    assert_eq!(h.message(), "", "1 度だけ知らせる");
    h.keys("C-x C-s");
    h.elapse();
    h.type_text("y");
    assert_eq!((h.disk("test.txt"), outside(&h)), ("ab", Outside::Same));
}

#[test]
fn the_setting_keeps_the_text() {
    let mut h = Harness::with_settings(Settings { auto_revert_clean: false, ..Settings::default() });
    h.open("a.txt", "|a");
    h.write("a.txt", "b");
    touch(&mut h);
    assert_eq!((h.text().as_str(), outside(&h)), ("a", Outside::Changed));
}

#[test]
fn a_missing_file_can_be_written_back() {
    let mut h = Harness::new("|a");
    let file = h.files.remove(&root().join("test.txt")).expect("file");
    touch(&mut h);
    assert_eq!((h.text().as_str(), outside(&h)), ("a", Outside::Gone));
    h.files.insert(root().join("test.txt"), file);
    touch(&mut h);
    assert_eq!(outside(&h), Outside::Same, "戻ってきた");
    h.files.clear();
    touch(&mut h);
    h.type_text("x").keys("C-x C-s");
    assert_eq!((h.disk("test.txt"), outside(&h)), ("xa", Outside::Same));
}

/// 自分で書いたものを、外での変更と間違えない。
#[test]
fn an_answer_from_before_a_save_is_ignored() {
    let mut h = Harness::new("a|");
    h.type_text("b");
    h.hold = true;
    touch(&mut h);
    let asked = std::mem::take(&mut h.held);
    h.hold = false;
    h.keys("C-x C-s");
    assert_eq!(h.disk("test.txt"), "ab");
    let Some(Effect::Start(request, _)) = asked.into_iter().next() else { panic!("調べていない") };
    let old = editor::FileState::Missing;
    let reply = Reply::States(vec![old]);
    let _ = h.send(Input::Host(HostEvent::Reply { request, reply, done: true }));
    assert_eq!(outside(&h), Outside::Same);
}

#[test]
fn a_change_while_checking_is_not_missed() {
    let mut h = Harness::new("|a");
    h.hold = true;
    touch(&mut h);
    touch(&mut h);
    assert_eq!(h.held.len(), 1, "重ねては調べない");
    h.reply();
    h.write("test.txt", "b");
    h.hold = true;
    touch(&mut h);
    h.reply();
    assert_eq!(h.text(), "b");
}

#[test]
fn folders_of_open_files_are_watched() {
    let mut h = Harness::default();
    assert_eq!(watched(&h), [""; 0].map(std::path::PathBuf::from));
    h.open("a/x.txt", "|");
    h.open("b/y.txt", "|");
    h.open("b/z.txt", "|");
    assert_eq!(watched(&h), [root().join("a"), root().join("b")]);
    h.keys("C-x k Enter C-x k Enter");
    assert_eq!(watched(&h), [root().join("a")]);
}

fn auto_save_wait(h: &Harness) -> Option<Duration> {
    h.effects.iter().find_map(|e| match e {
        Effect::Timer { after, .. } => Some(*after),
        _ => None,
    })
}

#[test]
fn edited_files_are_saved_from_time_to_time() {
    let mut h = Harness::new("a|");
    assert_eq!(auto_save_wait(&h), None, "変更が無ければ計らない");
    h.type_text("b").type_text("c");
    assert_eq!(auto_save_wait(&h), Some(Duration::from_secs(300)));
    h.elapse();
    assert_eq!((h.disk("test.txt"), auto_save_wait(&h)), ("abc", None));
    assert!(h.message().starts_with("Auto-saved "));
    h.type_text("d").command("auto-save");
    h.elapse();
    assert_eq!(h.disk("test.txt"), "abc", "止めたら書かない");
}

#[test]
fn auto_save_never_overwrites_nor_asks() {
    let mut h = Harness::new("a|");
    h.type_text("b");
    h.write("test.txt", "other");
    h.elapse();
    assert_eq!((h.disk("test.txt"), outside(&h)), ("other", Outside::Changed));
    assert_eq!(h.editor.prompt(), None);
    h.elapse();
    assert_eq!((h.disk("test.txt"), h.editor.prompt()), ("other", None));
    h.type_text("c");
    assert_eq!(auto_save_wait(&h), None, "決まるまで計らない");
}

#[test]
fn a_save_asked_for_during_an_auto_save_still_asks() {
    let mut h = Harness::new("a|");
    h.type_text("b");
    h.write("test.txt", "other");
    h.hold = true;
    h.elapse();
    h.keys("C-x C-s");
    h.reply();
    h.elapse();
    assert!(h.editor.prompt().is_some(), "使う人が頼んだ保存なので尋ねる");
}

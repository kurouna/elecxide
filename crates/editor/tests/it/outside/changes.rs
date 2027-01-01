//! 外での変更と、自動保存。元: elecxzy `hooks/{useExternalRevert,useAutoSave}.test.ts`

use std::time::Duration;

use editor::{Effect, HostEvent, Input, LoadedFile, Outside, Reply, Revision, Task};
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
    let is_check = |e: &&Effect| matches!(e, Effect::Start(_, Task::Stat(_)));
    assert_eq!(h.held.iter().filter(is_check).count(), 1, "重ねては調べない");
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

/// 読めないファイルを、読もうとし続けない。
#[test]
fn a_file_that_cannot_be_read_is_tried_once() {
    let mut h = Harness::new("|a");
    h.unreadable.insert(root().join("test.txt"));
    h.write("test.txt", "b");
    touch(&mut h);
    assert_eq!((h.text().as_str(), outside(&h)), ("a", Outside::Changed));
    h.unreadable.clear();
    h.elapse();
    assert_eq!(h.text(), "a", "変わっていなければ読まない");
    h.write("test.txt", "c");
    touch(&mut h);
    assert_eq!((h.text().as_str(), outside(&h)), ("c", Outside::Same));
}

/// 書き換わった行の中にいたカーソルは、同じ行の同じ文字数の所に残る。バイト数ではない。
#[test]
fn the_cursor_stays_at_the_same_character() {
    for (before, now, after) in [
        ("a\n日本語|x\nb", "a\nabcdefghijkl\nb", "a\nabc|defghijkl\nb"),
        ("a\nabc|defghijkl\nb", "a\n日本語x\nb", "a\n日本語|x\nb"),
        ("a\nabcdef|\nb", "a\n日本\nb", "a\n日本|\nb"),
    ] {
        let mut h = Harness::new(before);
        h.write("test.txt", now);
        touch(&mut h);
        assert_eq!(h.state(), after);
    }
}

#[test]
fn a_change_while_reading_is_seen_a_little_later() {
    let mut h = Harness::new("|a");
    h.write("test.txt", "b");
    touch(&mut h);
    h.write("test.txt", "c");
    assert_eq!(h.text(), "b");
    h.elapse();
    assert_eq!(h.text(), "c");
}

/// 読み直したら書き換えられなくなっていたことは、読み直しの知らせに隠れない。自動でも、使う人が頼んでも同じ。
/// 元: elecxzy `hooks/useExternalRevert.test.ts` 「取り込んだ内容が lossy なら」
#[test]
fn a_file_that_became_read_only_is_locked_with_a_word() {
    for (is_lossy, why) in [(true, "some bytes are not valid utf-8"), (false, "the file is read-only")] {
        for is_asked in [false, true] {
            let mut h = Harness::new("|a");
            h.write("test.txt", "b\r\nc\n");
            let path = root().join("test.txt");
            _ = if is_lossy { h.lossy.insert(path) } else { h.locked.insert(path) };
            if is_asked {
                h.command("revert-buffer");
            } else {
                touch(&mut h);
            }
            assert!(h.editor.buffer().read_only);
            assert_eq!(h.message(), format!("Reloaded test.txt read-only: {why}"), "{is_asked}");
            // 変わらなければ、ふつうの知らせ
            h.keys("C-f");
            h.write("test.txt", "d");
            touch(&mut h);
            assert_eq!((h.text().as_str(), h.editor.buffer().read_only), ("d", true));
            assert_eq!(h.message(), "Reloaded test.txt: it changed on disk");
        }
    }
}

/// 読んでいる間に別の名前で保存したら、前のファイルの中身を入れない。
#[test]
fn saving_drops_what_was_being_read() {
    let mut h = Harness::new("|a");
    h.write("test.txt", "b");
    h.hold = true;
    touch(&mut h);
    let check = h.held.remove(0);
    let Effect::Start(request, _) = check else { panic!("{check:?}") };
    let state = editor::FileState::Present(h.files[&root().join("test.txt")].stamp);
    let _ = h.send(Input::Host(HostEvent::Reply { request, reply: Reply::States(vec![state]), done: true }));
    let is_load = |e: &mut Effect| matches!(e, Effect::Start(_, Task::Reload { .. }));
    let load: Vec<_> = h.held.extract_if(.., is_load).collect();
    let [Effect::Start(request, Task::Reload { basis, .. })] = &load[..] else { panic!("{load:?}") };
    h.execute("write-file", &[&root().join("new.txt").to_string_lossy()]);
    h.reply();
    let old = LoadedFile {
        content: Revision::new(basis.clone(), "b".into()).into(),
        encoding: "utf-8".into(),
        stamp: h.files[&root().join("test.txt")].stamp,
        lossy: false,
        read_only: false,
    };
    let _ = h.send(Input::Host(HostEvent::Reply {
        request: *request,
        reply: Reply::Reloaded(Ok(old)),
        done: true,
    }));
    assert_eq!((h.text().as_str(), h.disk("new.txt"), h.disk("test.txt")), ("a", "a", "b"));
}

/// 返事を待たせて、外で変わったファイルの読み直しを頼んだところまで進める。
fn start_reading(h: &mut Harness, content: &str) {
    h.write("test.txt", content);
    h.hold = true;
    touch(h);
    h.reply_once();
    let [Effect::Start(_, Task::Reload { .. })] = &h.held[..] else { panic!("{:?}", h.held) };
}

/// 読んで違いを求める間も打てる。打ったものは消えない。
#[test]
fn typing_while_reading_again_is_kept() {
    let mut h = Harness::new("a|");
    start_reading(&mut h, "other");
    h.type_text("b");
    h.reply();
    assert_eq!((h.text().as_str(), outside(&h)), ("ab", Outside::Changed));
}

/// 求めた編集は、頼んだときの本文に当てるもの。本文が進んでいたら、今の本文から求め直す。
#[test]
fn a_reload_of_an_older_text_is_asked_again() {
    let mut h = Harness::new("one\ntwo|");
    start_reading(&mut h, "one\nTWO\nthree");
    h.keys("M-<").type_text("zero").keys("C-/");
    assert!(!h.editor.buffer().is_modified());
    h.reply();
    assert_eq!((h.text().as_str(), outside(&h)), ("one\nTWO\nthree", Outside::Same));
    h.keys("C-/");
    assert_eq!(h.text(), "one\ntwo");
}

#[test]
fn reading_again_keeps_the_read_only_mode_the_user_chose() {
    let mut h = Harness::new("|a");
    h.keys("C-x C-q");
    h.write("test.txt", "b");
    touch(&mut h);
    assert_eq!((h.text().as_str(), h.editor.buffer().read_only), ("b", true));
    h.keys("C-x C-q");
    h.locked.insert(root().join("test.txt"));
    h.write("test.txt", "c");
    touch(&mut h);
    assert!(h.editor.buffer().read_only, "ファイルが書き込めなくなった");
    h.keys("C-x C-q");
    h.write("test.txt", "d");
    touch(&mut h);
    assert_eq!((h.text().as_str(), h.editor.buffer().read_only), ("d", false));
}

#[test]
fn repositories_of_closed_files_are_not_watched() {
    let mut h = Harness::default();
    h.git = Some(Box::new(|_, _| Ok(String::new())));
    h.open("a/x.txt", "|");
    assert!(watched(&h).contains(&root().join(".git")), "{:?}", watched(&h));
    h.keys("C-x k Enter");
    assert!(!watched(&h).contains(&root().join(".git")), "{:?}", watched(&h));
}

/// 外で改行が変わったら、次の保存もそれに合わせる。
#[test]
fn the_line_endings_of_the_file_are_followed() {
    let mut h = Harness::new("a|\nb");
    h.write("test.txt", "a\r\nb\r\nc");
    touch(&mut h);
    h.type_text("x").keys("C-x C-s");
    assert_eq!((h.text().as_str(), h.disk("test.txt")), ("ax\nb\nc", "ax\r\nb\r\nc"));
}

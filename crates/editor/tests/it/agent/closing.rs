//! 会話を閉じる。失うものがあれば尋ね、書きかけは次の会話へ移す。

use agent::{Event, Opening};
use testkit::root;

use super::several::*;
use super::{TOGGLE, finished, message, panes, said, says, started, talk, trusting};

/// 閉じた会話の書きかけに書いた名前は、移った先のフォルダから見た名前になる。元の会話に戻した依頼の名前は変わらない。
#[test]
fn names_follow_the_message_to_another_folder() {
    let full = root().join("app").join("a.rs").to_string_lossy().replace('\\', "/");
    let mut h = super::folder::workspace(&["app", "lib"]);
    h.open("app/a.rs", "|");
    h.command(TOGGLE).keys("y");
    work(&mut h, 0, true);
    h.command("agent-add-context").keys("C-x o");
    h.open("lib/b.rs", "|");
    h.command(NEW).keys("y");
    assert_eq!((title(&h).as_str(), message(&h)), ("Claude  2/2", format!("{full}\n")));
    hear(&mut h, 1, vec![Event::Ready]);
    h.command(CLOSE);
    assert_eq!((title(&h).as_str(), message(&h).as_str()), ("Claude", "a.rs\n"));
}

#[test]
fn closing_asks_only_when_something_would_be_lost() {
    // 手が空いていて、後で開ける
    let mut h = working(2);
    hear(&mut h, 1, vec![finished()]);
    h.type_text("half").command(CLOSE);
    assert_eq!((label(&h), title(&h).as_str(), message(&h).as_str()), (None, "Claude", "half"));
    assert!(is_cancelled(&h, started(&h)[1].0) && said(&h).contains("task0"), "{}", said(&h));
    // 働いている。待たせた依頼も、次の会話の書く所へ
    let mut h = working(2);
    h.type_text("next").keys("Enter").type_text("half").command(CLOSE);
    assert_eq!(label(&h).as_deref(), Some("Claude is still working: stop it and close? (y or n) "));
    h.keys("n");
    assert_eq!(title(&h), "Claude  2/2");
    h.command(CLOSE).keys("y");
    assert_eq!((title(&h).as_str(), message(&h).as_str()), ("Claude", "next\n\nhalf"));
    h.keys("C-a C-k C-k C-k C-k M-p");
    assert_eq!(message(&h), "next\n\nhalf", "消しても、履歴から出せる");
    // 後で開けない
    let mut h = trusting();
    h.command(TOGGLE);
    work(&mut h, 0, false);
    hear(&mut h, 0, vec![finished()]);
    h.command(CLOSE);
    assert_eq!(label(&h).as_deref(), Some("You cannot open this conversation again: close it? (y or n) "));
}

/// 最後の 1 つなら、空の会話にする。遅れて届いたものは、入らない。
#[test]
fn closing_the_last_one_leaves_an_empty_one() {
    let mut h = working(1);
    h.hold = true;
    hear(&mut h, 0, vec![says("late"), finished()]);
    h.command(CLOSE);
    h.reply();
    hear(&mut h, 0, vec![says("later")]);
    assert_eq!((title(&h).as_str(), started(&h).len()), ("Claude", 1), "起こしもしない");
    assert!(!talk(&h).contains("late") && !talk(&h).contains("task0"), "{}", talk(&h));
    assert_eq!(panes(&h).len(), 2);
    h.type_text("go").keys("Enter");
    assert_eq!((started(&h).len(), openings(&h).last()), (2, Some(&Opening::default())));
}

/// 隠したまま閉じても、どれを閉じたかが分かる。
#[test]
fn closing_tells_what_was_closed() {
    let mut h = working(1);
    hear(&mut h, 0, vec![Event::Titled("Alpha".into()), finished()]);
    h.command(TOGGLE).command(CLOSE);
    assert_eq!(h.message(), "Closed Alpha");
    assert_eq!(panes(&h).len(), 0, "隠れたまま");
}

/// 閉じた会話の依頼は、履歴にも、移った先から見た名前で残る。始めていない会話の名前も、フォルダを覚えている。
#[test]
fn a_closed_message_names_the_same_files() {
    let full = root().join("lib").join("b.rs").to_string_lossy().replace('\\', "/");
    let mut h = super::folder::workspace(&["app", "lib"]);
    h.open("app/a.rs", "|");
    h.command(TOGGLE).keys("y");
    work(&mut h, 0, true);
    h.keys("C-x o");
    h.open("lib/b.rs", "|");
    h.command(NEW).keys("y");
    hear(&mut h, 1, vec![Event::Ready]);
    h.command("agent-add-context");
    assert_eq!(message(&h), "b.rs\n");
    h.command(CLOSE);
    assert_eq!(message(&h), format!("{full}\n"));
    h.keys("M-< C-k C-k M-p");
    assert_eq!(message(&h), format!("{full}\n"));
}

/// 閉じた会話のバッファは、残らない。
#[test]
fn a_closed_conversation_leaves_nothing() {
    let mut h = working(1);
    h.command(NEW);
    let composer = h.editor.view().buffer;
    h.command(CLOSE);
    assert!(h.editor.view().buffer != composer && h.editor.buffer_of(composer).is_none());
}

/// 起こす前に閉じても、足した名前は、同じファイルを指す。
#[test]
fn closing_before_the_start_keeps_the_folder_of_the_names() {
    let mut h = super::folder::workspace(&["app", "lib"]);
    h.open("app/a.rs", "|");
    h.command("agent-add-context").command(CLOSE);
    assert_eq!(message(&h), "a.rs\n");
    h.keys("C-x o");
    h.open("lib/b.rs", "|");
    h.command("agent-send");
    h.keys("y");
    assert_eq!(started(&h).last().expect("an agent").2, root().join("app"), "{}", h.message());
}

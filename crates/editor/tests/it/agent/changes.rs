//! 番の終わりに並んだファイルから、変更を見直す。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

use agent::{Event, Place, ToolChange, ToolKind, ToolState};
use editor::{HostEvent, Input, WindowFrame};
use git::Operation;
use testkit::{Harness, root};

use super::{TOGGLE, finished, hear, message, panes, press, ready, said};

/// git の様子と、記録してある中身。
#[derive(Default)]
struct Repository {
    status: String,
    refuses: Option<String>,
    head: BTreeMap<String, String>,
}

type Shared = Rc<RefCell<Repository>>;

const MAIN: &str = "# branch.oid 1\0# branch.head main\0";

fn with_git(h: &mut Harness, entries: &str) -> Shared {
    let repository = Shared::default();
    repository.borrow_mut().status = [MAIN, entries].concat();
    let shared = repository.clone();
    h.git = Some(Box::new(move |operation, _| {
        let r = shared.borrow();
        match operation {
            Operation::Status => r.refuses.clone().map_or(Ok(r.status.clone()), Err),
            Operation::Show { path, .. } => r.head.get(path).cloned().ok_or("fatal: no text".into()),
            _ => Ok(String::new()),
        }
    }));
    let _ = h.send(Input::Host(HostEvent::Touched));
    repository
}

/// 道具が `paths` を変えた番の終わり。
fn edited(h: &mut Harness, paths: &[PathBuf]) {
    h.type_text("go").keys("Enter");
    let places = paths.iter().map(|path| Place { path: path.clone(), line: None }).collect();
    let tool = ToolChange {
        id: format!("{paths:?}"),
        kind: Some(ToolKind::Edit),
        state: Some(ToolState::Done),
        places: Some(places),
        ..ToolChange::default()
    };
    hear(h, vec![Event::Tool(tool), finished()]);
}

const CHANGED: &str = "1 .M N... 1 1 1 a a a.rs\u{0}2 R. N... 1 1 1 a a R100 to.rs\0from.rs\u{0}1 .D N... 1 1 1 a a gone.rs\0? new.rs\0";

fn harness() -> (Harness, Shared) {
    let mut h = ready();
    for (name, text) in [("a.rs", "after"), ("to.rs", "moved"), ("new.rs", "fresh"), ("same.rs", "same")] {
        h.write(name, text);
    }
    let repository = with_git(&mut h, CHANGED);
    for (name, text) in [("a.rs", "before"), ("from.rs", "moved"), ("gone.rs", "was")] {
        repository.borrow_mut().head.insert(name.into(), text.into());
    }
    edited(
        &mut h,
        &["a.rs", "to.rs", "gone.rs", "same.rs", "new.rs", "lost.rs"].map(|name| root().join(name)),
    );
    (h, repository)
}

/// 本文のペインの名前と中身。
fn bodies(h: &Harness) -> Vec<(String, String)> {
    let body = |w: &WindowFrame| {
        let rows: Vec<&str> = w.rows.iter().map(|r| r.text.as_str()).collect();
        (w.mode_line.name.trim().to_owned(), rows.join("\n"))
    };
    h.frame().windows.iter().filter(|w| !w.is_panel).map(body).collect()
}

fn names(h: &Harness) -> Vec<String> {
    bodies(h).into_iter().map(|(name, _)| name).collect()
}

fn is_talk_shown(h: &Harness) -> bool {
    !panes(h).is_empty()
}

#[test]
fn a_changed_file_is_compared_with_the_last_commit() {
    for (name, left, right) in [
        ("a.rs", "a.rs <HEAD>", "a.rs"),
        ("to.rs", "from.rs <HEAD>", "to.rs"),
        ("gone.rs", "gone.rs <HEAD>", "gone.rs <none>"),
        ("new.rs", "new.rs <none>", "new.rs"),
    ] {
        let (mut h, _) = harness();
        press(&mut h, name);
        assert_eq!(names(&h), [left, right], "{}", h.message());
        assert!(is_talk_shown(&h), "続けて次を押せるよう、残す");
        assert!(!h.editor.accepts_text(), "比べているペインへ移る");
    }
}

/// 続けて押しても、比べ終えれば、初めの画面に戻る。
#[test]
fn one_after_another() {
    let (mut h, _) = harness();
    let before = names(&h);
    press(&mut h, "a.rs");
    press(&mut h, "new.rs");
    assert_eq!(names(&h), ["new.rs <none>", "new.rs"]);
    h.command("diff-quit");
    assert_eq!(names(&h), before);
    assert!(is_talk_shown(&h));
}

/// 次のファイルは、押した行の中から。変わっていないものは飛ばす。Git のサイドバーは、開いていなくてよい。
#[test]
fn the_next_file_is_of_the_same_line() {
    let (mut h, _) = harness();
    press(&mut h, "to.rs");
    h.command("diff-next-file");
    assert_eq!(names(&h)[0], "gone.rs <HEAD>");
    h.command("diff-next-file");
    assert_eq!(names(&h)[0], "new.rs <none>", "`same.rs` は飛ばす");
    h.command("diff-next-file");
    assert_eq!((names(&h)[0].as_str(), h.message()), ("new.rs <none>", "No more changed files"));
    h.command("diff-previous-file").command("diff-previous-file").command("diff-previous-file");
    assert_eq!(names(&h)[0], "a.rs <HEAD>");
    h.command("diff-previous-file");
    assert_eq!(h.message(), "No previous changed files");
}

#[test]
fn what_cannot_be_compared_is_opened() {
    let (mut h, repository) = harness();
    press(&mut h, "same.rs");
    assert_eq!(bodies(&h), [("same.rs".into(), "same".into())]);
    assert_eq!(h.message(), "No changes since the last commit", "押し間違いと見分けられる");
    press(&mut h, "lost.rs");
    assert!(h.message().starts_with("No such file") && h.message().contains("lost.rs"), "{}", h.message());
    assert_eq!(names(&h), ["same.rs"], "空の本文を作らない");
    // 読めない保管庫
    repository.borrow_mut().refuses = Some("This repository is not trusted".into());
    press(&mut h, "a.rs");
    assert_eq!(bodies(&h), [("a.rs".into(), "after".into())]);
    assert_eq!(h.message(), "Not compared: This repository is not trusted");
    // 保管庫の外
    let mut h = ready();
    h.write("b.rs", "text");
    edited(&mut h, &[root().join("b.rs")]);
    press(&mut h, "b.rs");
    assert_eq!((bodies(&h), h.message()), (vec![("b.rs".into(), "text".into())], "Not in a Git repository"));
    assert!(is_talk_shown(&h));
}

/// 待つ間にほかへ移ったら、画面を取り上げない。続けて押したら、後のものだけ。
#[test]
fn an_answer_that_comes_late_is_dropped() {
    let (mut h, _) = harness();
    let before = names(&h);
    h.hold = true;
    press(&mut h, "a.rs");
    h.command(TOGGLE);
    h.reply();
    assert_eq!(names(&h), before);
    let (mut h, _) = harness();
    h.hold = true;
    press(&mut h, "a.rs");
    press(&mut h, "new.rs");
    h.reply();
    assert_eq!(names(&h), ["new.rs <none>", "new.rs"]);
}

#[test]
fn a_network_file_is_not_touched() {
    if cfg!(windows) {
        let mut h = ready();
        with_git(&mut h, "");
        edited(&mut h, &[PathBuf::from(r"\\host\share\a.rs")]);
        press(&mut h, "a.rs");
        assert!(h.message().starts_with("Not opened"), "{}", h.message());
        press(&mut h, "See all changes");
        assert!(h.message().starts_with("Not opened"), "{}", h.message());
        // 会話を並べる仕事は、名前を文字として持つだけ
        assert!(h.shares.iter().all(|touched| touched.contains("Typeset")), "{:?}", h.shares);
    }
}

/// 待つ間に書く所へ移って打っていれば、そこを離れさせない。打った文字が、比べているペインのキーになってしまう。
#[test]
fn typing_is_not_interrupted() {
    for what in ["a.rs", "See all changes"] {
        let (mut h, _) = harness();
        let before = names(&h);
        h.hold = true;
        press(&mut h, what);
        let window = panes(&h)[1].id;
        let _ = h.send(Input::Click { window, x: 0., y: 0.5, extend: false, clicks: 1 });
        h.type_text("please ");
        h.reply();
        h.type_text("push");
        assert!(message(&h).contains("please push"), "{what}: {}", message(&h));
        assert_eq!((names(&h), repository(&h)), (before, None), "{what}");
    }
    // 尋ねている間も
    for what in ["a.rs", "See all changes"] {
        let (mut h, _) = harness();
        let before = names(&h);
        h.hold = true;
        press(&mut h, what);
        h.keys("M-x");
        h.reply();
        assert!(h.editor.prompt().is_some(), "{what}");
        assert_eq!((names(&h), repository(&h)), (before, None), "{what}");
    }
}

/// 比べている間に、比べるもののないファイルを開いても、片側だけが替わった画面を残さない。
#[test]
fn opening_ends_the_comparison() {
    let (mut h, _) = harness();
    press(&mut h, "a.rs");
    press(&mut h, "same.rs");
    assert_eq!(names(&h), ["same.rs"]);
    h.command("diff-quit");
    assert_eq!(h.message(), "Not in a comparison");
}

/// 中身を読めないものが 1 つあっても、そこで止まらない。
#[test]
fn an_unreadable_file_is_passed() {
    let (mut h, repository) = harness();
    repository.borrow_mut().head.remove("gone.rs");
    press(&mut h, "to.rs");
    h.command("diff-next-file");
    assert_eq!(names(&h)[0], "new.rs <none>");
    assert!(h.message().starts_with("Skipped gone.rs (fatal: no text); 1 difference"), "{}", h.message());
    h.command("diff-previous-file");
    assert_eq!(names(&h)[0], "from.rs <HEAD>");
    repository.borrow_mut().head.remove("a.rs");
    press(&mut h, "a.rs");
    assert_eq!((names(&h), h.message()), (vec!["a.rs".into()], "Not compared: fatal: no text"));
}

/// 次を待つ間に、比べるのをやめるか、ほかのものを比べ始めたら、次は要らない。
#[test]
fn the_next_file_is_dropped_when_the_comparison_is_over() {
    let (mut h, _) = harness();
    let before = names(&h);
    press(&mut h, "a.rs");
    h.hold = true;
    h.command("diff-next-file").command("diff-quit");
    h.reply();
    assert_eq!(names(&h), before);

    let (mut h, _) = harness();
    for name in ["p.txt", "q.txt"] {
        h.open(name, "|x");
    }
    press(&mut h, "a.rs");
    h.hold = true;
    h.command("diff-next-file").execute("diff-buffers", &["p.txt", "q.txt"]);
    h.reply();
    assert_eq!(names(&h), ["p.txt", "q.txt"]);
}

/// 記録から外しただけで、ファイルは残っている。
#[test]
fn a_file_only_removed_from_the_index_is_there() {
    let (mut h, repository) = harness();
    repository.borrow_mut().status = [MAIN, "1 D. N... 1 1 1 a a a.rs\0? a.rs\0"].concat();
    press(&mut h, "a.rs");
    assert_eq!(names(&h), ["a.rs <HEAD>", "a.rs"]);
}

/// 変えた後で、使う人が名前を変えた。
#[test]
fn a_file_renamed_afterwards_is_found() {
    let (mut h, _) = harness();
    edited(&mut h, &[root().join("from.rs")]);
    press(&mut h, "from.rs");
    assert_eq!(names(&h), ["from.rs <HEAD>", "to.rs"]);
}

/// まだ 1 つも記録していない保管庫と、仕事のフォルダより下の保管庫。
#[test]
fn other_repositories_are_compared_too() {
    let (mut h, repository) = harness();
    repository.borrow_mut().status = "# branch.oid (initial)\0# branch.head main\0? new.rs\0".into();
    press(&mut h, "new.rs");
    assert_eq!(names(&h), ["new.rs <none>", "new.rs"]);

    let (mut h, _) = harness();
    h.inner_tree = Some(root().join("inner"));
    h.write("inner/a.rs", "inside");
    let _ = h.send(Input::Host(HostEvent::Touched));
    edited(&mut h, &[root().join("inner/a.rs")]);
    press(&mut h, "a.rs");
    assert_eq!((names(&h)[0].as_str(), bodies(&h)[1].1.trim()), ("a.rs <HEAD>", "inside"));
}

/// Git のサイドバーの、先頭の行に添えた保管庫。
fn repository(h: &Harness) -> Option<String> {
    let panel = h.frame().windows.into_iter().find(|w| w.is_panel && w.mode_line.name == "Git")?;
    Some(panel.rows.iter().map(|row| row.text.as_str()).collect::<Vec<_>>().join("\n"))
}

/// 見ているファイルとは別の保管庫でも開く。本文で別のファイルへ移るか、閉じるまでのこと。
#[test]
fn all_the_changes_are_of_the_repository_of_the_file() {
    let mut h = ready();
    h.inner_tree = Some(root().join("inner"));
    h.open("out.rs", "|");
    h.write("inner/a.rs", "x");
    with_git(&mut h, CHANGED);
    h.command(TOGGLE);
    edited(&mut h, &[root().join("inner/a.rs")]);
    press(&mut h, "See all changes");
    assert!(repository(&h).expect("the Git sidebar").contains("a.rs"), "{:?}", repository(&h));
    // 送る先で確かめる。見えているものと違う保管庫に、記録しない
    let inner = root().join("inner");
    h.keys("P y");
    assert_eq!(h.git_wrote, std::slice::from_ref(&inner));
    h.keys("g P y");
    assert_eq!(h.git_wrote, [inner.clone(), inner.clone()], "調べ直しても、そのまま");
    h.keys("C-x o");
    h.open("out2.rs", "|");
    h.command("toggle-git-sidebar").keys("P y");
    assert_eq!(h.git_wrote, [inner.clone(), inner, root()], "別のファイルへ移れば、そのファイルのもの");
}

/// 外の保管庫を見ながら、中の保管庫の変更を出したところ。
fn inner_changes() -> (Harness, PathBuf) {
    let mut h = ready();
    h.inner_tree = Some(root().join("inner"));
    h.open("out.rs", "|");
    h.write("inner/a.rs", "x");
    with_git(&mut h, CHANGED).borrow_mut().head.insert("gone.rs".into(), "was".into());
    // 前に見ていた保管庫がある
    h.command("toggle-git-sidebar").command("toggle-git-sidebar");
    h.command(TOGGLE);
    edited(&mut h, &[root().join("inner/a.rs")]);
    press(&mut h, "See all changes");
    (h, root().join("inner"))
}

/// 差分や比較はファイルでないものを本文に出す。それで、別の保管庫に送ることにはならない。
#[test]
fn looking_at_a_change_does_not_move_to_another_repository() {
    let (mut h, inner) = inner_changes();
    h.keys("Down Down Right P y");
    assert_eq!(h.git_wrote, std::slice::from_ref(&inner), "差分を見た");
    let (mut h, inner) = inner_changes();
    h.command("panel-toggle-pin").keys("Down Down Down Enter");
    assert_eq!(names(&h), ["gone.rs <HEAD>", "gone.rs <none>"]);
    let window = h.frame().windows.iter().find(|w| w.is_panel).expect("the Git sidebar").id;
    let _ = h.send(Input::Click { window, x: 0., y: 0.5, extend: false, clicks: 1 });
    h.keys("P y");
    assert_eq!(h.git_wrote, [inner], "消えたファイルを比べた");
}

/// 閉じて開き直せば、見ているファイルの保管庫に戻る。別の所に保存し直しても。
#[test]
fn the_repository_shown_on_request_is_let_go() {
    let (mut h, _) = inner_changes();
    h.command("toggle-git-sidebar").command("toggle-git-sidebar").keys("P y");
    assert_eq!(h.git_wrote, [root()], "閉じて開き直した");
    let (mut h, _) = inner_changes();
    h.command("panel-toggle-pin").keys("C-x o").execute("write-file", &["moved.rs"]);
    h.command("toggle-git-sidebar").keys("P y");
    assert_eq!(h.git_wrote, [root()], "保存し直した");
}

#[test]
fn outside_a_repository_it_says_so() {
    let mut h = ready();
    edited(&mut h, &[root().join("a.rs")]);
    press(&mut h, "See all changes");
    assert_eq!((h.message(), repository(&h)), ("Not in a Git repository", None));
    assert!(said(&h).contains("Edited with tools: a.rs"), "{}", said(&h));
}

/// 道具の触った所を押しただけで、ほかの PC に名乗らせない。
#[test]
fn a_network_path_of_a_tool_is_not_opened() {
    let mut h = ready();
    h.type_text("go").keys("Enter");
    let tool = agent::ToolChange {
        id: "t".into(),
        title: Some("Read it".into()),
        places: Some(vec![agent::Place { path: "//host/share/a.rs".into(), line: None }]),
        ..agent::ToolChange::default()
    };
    hear(&mut h, vec![Event::Tool(tool)]);
    press(&mut h, "a.rs");
    assert!(h.message().starts_with("Not opened:"), "{}", h.message());
}

/// 道具が書いたままのパスは、`..` を含むことがある。同じファイルは 1 つに数え、git の言う名前と比べられる。
#[test]
fn a_path_that_goes_up_is_the_same_file() {
    let (mut h, _) = harness();
    let (up, absolute) = (PathBuf::from("sub/../a.rs"), root().join("sub").join("..").join("a.rs"));
    edited(&mut h, &[up, absolute, root().join("a.rs")]);
    assert!(said(&h).contains("Edited with tools: a.rs  ·"), "{}", said(&h));
    press(&mut h, "a.rs");
    assert_eq!(names(&h), ["a.rs <HEAD>", "a.rs"], "{}", h.message());

    let mut h = ready();
    h.inner_tree = Some(root().join("inner"));
    h.open("out.rs", "|");
    with_git(&mut h, CHANGED);
    h.command(TOGGLE);
    edited(&mut h, &[root().join("out").join("..").join("inner").join("a.rs")]);
    press(&mut h, "See all changes");
    h.keys("P y");
    assert_eq!(h.git_wrote, [root().join("inner")]);
}

/// 道具は区切りをいつも `/` で書くことがある。伝えるときは、OS の区切りにそろえる。
#[test]
fn a_missing_file_is_named_as_the_os_writes_it() {
    let (mut h, _) = harness();
    edited(&mut h, &[PathBuf::from("sub/none.rs")]);
    press(&mut h, "none.rs");
    assert_eq!(h.message(), format!("No such file: {}", root().join("sub").join("none.rs").display()));
}

/// 初めのファイルが保管庫の外でも、ほかのものの保管庫を見せる。
#[test]
fn the_first_repository_of_the_files_is_shown() {
    let mut h = ready();
    with_git(&mut h, CHANGED);
    let outside = root().parent().expect("a parent").join("elsewhere");
    edited(&mut h, &[outside.join("plan.md"), outside.join("b.md"), root().join("a.rs")]);
    press(&mut h, "See all changes");
    assert!(repository(&h).is_some(), "{}", h.message());
}

/// 続けて頼んだら、前のものはやめる。
#[test]
fn asking_again_cancels_the_one_before() {
    let (mut h, _) = harness();
    h.hold = true;
    let cancelled = |h: &Harness| h.effects.iter().filter(|e| matches!(e, editor::Effect::Cancel(_))).count();
    press(&mut h, "See all changes");
    let before = cancelled(&h);
    press(&mut h, "See all changes");
    assert_eq!(cancelled(&h), before + 1);
    h.reply();
    assert!(repository(&h).is_some());
}

/// 道具は、いくつのフォルダでも触れる。数だけ git に尋ねたり、待たせたりしない。
#[test]
fn many_folders_are_not_all_asked_about() {
    let mut h = ready();
    with_git(&mut h, CHANGED);
    let outside = root().parent().expect("a parent").join("elsewhere");
    let files: Vec<PathBuf> = (0..10_000).map(|n| outside.join(n.to_string()).join("a.md")).collect();
    edited(&mut h, &files);
    stopwatch::within(std::time::Duration::from_secs(2), || press(&mut h, "See all changes"));
    assert_eq!(h.message(), "Not in a Git repository");
    let asked =
        h.effects.iter().filter(|e| matches!(e, editor::Effect::Start(_, editor::Task::Project { .. })));
    assert!(asked.count() < 30);
}

/// git は区切りをいつも `/` で、名前を記録したときの大文字と小文字で言う。道具の書くパスは、そのどちらとも違うことがある。
#[test]
fn a_path_is_found_by_its_parts() {
    if !cfg!(windows) {
        return;
    }
    let mut h = ready();
    h.write("src/One.rs", "after");
    let repository = with_git(&mut h, "1 .M N... 1 1 1 a a src/One.rs\0");
    repository.borrow_mut().head.insert("src/One.rs".into(), "before".into());
    edited(&mut h, &[root().join("SRC").join("one.rs")]);
    press(&mut h, "SRC\\one.rs");
    assert_eq!(names(&h), ["One.rs <HEAD>", "One.rs"], "{}", h.message());
}

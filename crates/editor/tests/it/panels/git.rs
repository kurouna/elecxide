//! Git サイドバー。元: elecxzy `src/utils/gitActions.test.ts`、`components/GitSidebar*.dom.test.tsx`

use std::cell::RefCell;
use std::rc::Rc;

use constants::git::CHANGES_MAX;
use editor::{Bottom, FileKind, HostEvent, Input, Preedit, Role, RowItem, WindowFrame};
use git::Operation;
use settings::Settings;
use testkit::{Harness, root};

/// 頼まれた書き込みと、`status` の答え。
#[derive(Default)]
struct Repository {
    status: String,
    /// `status` を断る理由。信頼すれば断らない。
    refuses: Option<String>,
    fails: Option<String>,
    written: Vec<Operation>,
    logs: usize,
    /// コミットのファイルを調べた回数。
    files: usize,
    /// コミットにある、ほかのファイルの数。
    extra: usize,
    /// ファイルを初めに調べたときは、読めない。
    is_slow: bool,
    /// 最後に記録した `src/one.rs`。
    head: Option<String>,
    /// `src/one.rs` を読めない訳。
    breaks: Option<String>,
    /// `src/one.rs` は、まだ記録していない。
    is_unborn: bool,
}

type Shared = Rc<RefCell<Repository>>;

const CLEAN: &str = "# branch.oid 1\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +1 -0\0";
const CHANGED: &str = "1 .M N... 1 1 1 a a src/one.rs\u{0}1 A. N... 1 1 1 a a new.rs\0? test.txt\0";

fn answer(repository: &Shared, operation: &Operation, is_trusted: bool) -> Result<String, String> {
    let mut r = repository.borrow_mut();
    if !operation.is_read() {
        assert!(is_trusted, "{operation:?}");
        r.written.push(operation.clone());
        return r.fails.clone().map_or(Ok(String::new()), Err);
    }
    match operation {
        Operation::Status => match r.refuses.clone().filter(|_| !is_trusted) {
            Some(reason) => Err(reason),
            None => Ok(r.status.clone()),
        },
        Operation::Log { has_unsent, .. } => {
            r.logs += 1;
            let unsent = if *has_unsent { "aaaaaaaaaa\u{1e}\n" } else { "" };
            Ok([unsent, "aaaaaaaaaa\u{1f}aaaaaaa\u{1f}Me\u{1f}2 days ago\u{1f}HEAD -> main\u{1f}feat: two\u{1e}\nbb\u{1f}b\u{1f}Me\u{1f}3 weeks ago\u{1f}\u{1f}one\u{1e}"].concat())
        }
        Operation::Show { .. } if r.breaks.is_some() => Err(r.breaks.clone().expect("reason")),
        Operation::Show { path, .. } if path == "old.rs" => Ok("before".into()),
        Operation::Show { revision, path } if path == "src/one.rs" && !r.is_unborn => {
            Ok(match revision.as_str() {
                "HEAD" => r.head.clone().unwrap_or("1\n3\n4".into()),
                _ => format!("{revision}\n3\n"),
            })
        }
        Operation::Show { path, .. } => {
            Err(format!("fatal: path '{path}' exists on disk, but not in 'HEAD'"))
        }
        Operation::Files { .. } => {
            r.files += 1;
            let extra: String = (0..r.extra).map(|n| format!("M\0{n}.rs\0")).collect();
            if r.files == 1 && r.is_slow {
                Err("busy".into())
            } else {
                Ok("M\0src/one.rs\0".to_owned() + &extra)
            }
        }
        _ => Ok("--- a/x\n+++ b/x\n@@ -1,2 +2,2 @@\n a\n-b\n+c\n@@ -9 +9 @@\n-d\n+e\n".into()),
    }
}

fn harness(is_trusted: bool) -> (Harness, Shared) {
    let trusted_repositories = if is_trusted { vec![root()] } else { Vec::new() };
    let mut h = Harness::with_settings(Settings { trusted_repositories, ..Settings::default() });
    let repository = Shared::default();
    repository.borrow_mut().status = [CLEAN, CHANGED].concat();
    let shared = repository.clone();
    h.git = Some(Box::new(move |operation, is_trusted| answer(&shared, operation, is_trusted)));
    h.open("src/one.rs", "1\n2\n3\n4|");
    h.open("test.txt", "|test");
    h.keys("C-c g");
    (h, repository)
}

/// サイドバーを選ぶ。
fn focus(h: &mut Harness) -> &mut Harness {
    if buffer_name(h) != "Git" {
        h.command("toggle-git-sidebar");
    }
    assert_eq!(buffer_name(h), "Git");
    h
}

fn panel(h: &Harness) -> Option<WindowFrame> {
    h.frame().windows.into_iter().find(|w| w.is_panel && w.mode_line.name == "Git")
}

fn lines(h: &Harness) -> Vec<String> {
    let rows = panel(h).expect("panel").rows.into_iter();
    rows.map(|r| r.text + &r.tail.map(|(tail, _)| format!("|{tail}")).unwrap_or_default()).collect()
}

fn line(h: &Harness) -> String {
    let w = panel(h).expect("panel");
    w.rows[w.cursor.expect("cursor").row].text.trim().to_owned()
}

fn bottom(h: &Harness) -> String {
    match h.frame().bottom {
        Bottom::Echo(s) => s,
        Bottom::Prompt { label, .. } => label,
    }
}

/// `text` で始まる行へ動く。
fn go_to(h: &mut Harness, text: &str) {
    h.keys("M-<");
    for _ in 0..30 {
        if line(h).trim_start_matches(['▸', '▾', ' ']).starts_with(text) {
            return;
        }
        h.keys("j");
    }
    panic!("no {text}: {:?}", lines(h));
}

/// 外で何か変わった。
fn touch(h: &mut Harness) {
    let _ = h.send(Input::Host(HostEvent::Touched));
}

/// 選んでいるペイン。
fn shown(h: &Harness) -> WindowFrame {
    h.frame().windows.into_iter().find(|w| w.is_active).expect("active")
}

fn buffer_name(h: &Harness) -> String {
    h.editor.buffer().name.clone()
}

#[test]
fn changes_and_history_are_listed() {
    let (h, _) = harness(false);
    let expected = [
        "  main|↑1",
        "▾ Changes|3",
        "    new.rs|A",
        "    one.rs  src|M",
        "    test.txt|U",
        "▾ History|",
        "  ▸ feat: two|↑ 2d",
        "  ▸ one|3w",
    ];
    assert_eq!(lines(&h), expected);
    assert_eq!((line(&h).as_str(), bottom(&h).as_str()), ("test.txt", "Not tracked yet: test.txt"));
}

#[test]
fn a_commit_opens_to_its_files() {
    let (mut h, _) = harness(false);
    go_to(&mut h, "feat");
    assert_eq!(bottom(&h), "aaaaaaa (HEAD -> main) Me, 2 days ago: feat: two");
    h.keys("Enter");
    assert_eq!(lines(&h)[6..8], ["  ▾ feat: two|↑ 2d", "      one.rs  src|M"]);
    h.keys("j Space");
    let frame = h.frame();
    let text = frame.windows.iter().find(|w| !w.is_panel).expect("text");
    assert_eq!(text.rows[0].text, "src/one.rs  aaaaaaa");
    assert!(panel(&h).expect("panel").is_active, "見るだけ");
    h.keys("q");
    assert_eq!(buffer_name(&h), "test.txt", "やめれば元に戻る");
}

#[test]
fn a_diff_leads_to_the_text() {
    let (mut h, _) = harness(false);
    go_to(&mut h, "one.rs");
    h.keys("Space C-x o");
    assert_eq!(buffer_name(&h), "*Git Diff*");
    let actions: Vec<_> = shown(&h).mode_line.actions.into_iter().map(|(_, text)| text).collect();
    assert_eq!(actions, ["n Next", "p Previous", "f Visit", "q Quit"]);
    h.keys("n n");
    assert_eq!(h.state(), "src/one.rs\n@@ -1,2 +2,2 @@\n a\n-b\n+c\n|@@ -9 +9 @@\n-d\n+e");
    h.keys("n p j j j Enter");
    assert_eq!((buffer_name(&h).as_str(), h.state().as_str()), ("one.rs", "1\n2\n|3\n4"));
}

/// 左右のペインの名前と本文。
fn sides(h: &Harness) -> Vec<(String, String)> {
    let windows = h.frame().windows.into_iter().filter(|w| !w.is_panel);
    let text = |w: &WindowFrame| h.editor.buffer_of(w.buffer).expect("buffer").text().to_string();
    windows.map(|w| (w.mode_line.name.clone(), text(&w))).collect()
}

fn side(name: &str, text: &str) -> (String, String) {
    (name.into(), text.into())
}

#[test]
fn a_change_is_compared_side_by_side() {
    let (mut h, _) = harness(false);
    go_to(&mut h, "one.rs");
    h.keys("Enter");
    assert_eq!(sides(&h), [side("one.rs <HEAD>", "1\n3\n4"), side("one.rs", "1\n2\n3\n4")]);
    assert!(panel(&h).is_none() && shown(&h).mode_line.name == "one.rs");
    h.keys("a");
    assert_eq!(sides(&h)[1].1, "1\n3\n4", "1 か所だけ元に戻せる");
    // 一覧の順に、ほかの変更も見る。まだ記録していないものは、左が空
    h.keys("N");
    assert_eq!(sides(&h), [side("test.txt <none>", ""), side("test.txt", "test")]);
    assert_eq!(h.keys("N").message(), "No more changed files");
    h.keys("P q");
    assert_eq!(sides(&h), [side("test.txt", "test")]);
    assert!(!h.editor.buffers().any(|(_, b)| b.name.contains('<')), "写しは残らない");
}

#[test]
fn a_commit_is_compared_with_the_one_before() {
    let (mut h, _) = harness(false);
    go_to(&mut h, "feat");
    h.keys("Enter j Enter");
    let expected =
        [side("one.rs <aaaaaaa^>", "aaaaaaaaaa^\n3\n"), side("one.rs <aaaaaaa>", "aaaaaaaaaa\n3\n")];
    assert_eq!(sides(&h), expected);
    h.keys("g");
    assert_eq!(sides(&h), expected, "コミットの中身は、変わらない");
    assert_eq!(h.keys("N").message(), "No more changed files");
}

#[test]
fn deleted_and_renamed_files_are_compared() {
    let (mut h, repository) = harness(false);
    let gone = "1 .D N... 1 1 1 a a src/one.rs\0";
    let moved = "2 R. N... 1 1 1 a a R100 test.txt\0src/one.rs\0";
    for (status, name, expected) in [
        (gone, "one.rs", [side("one.rs <HEAD>", "1\n3\n4"), side("one.rs <none>", "")]),
        (moved, "test.txt", [side("one.rs <HEAD>", "1\n3\n4"), side("test.txt", "test")]),
    ] {
        repository.borrow_mut().status = [CLEAN, status].concat();
        touch(&mut h);
        go_to(&mut h, name);
        h.keys("Enter");
        assert_eq!(sides(&h), expected);
        h.keys("q C-c g");
    }
}

/// 子の保管庫のように、中身を見せられないもの。
#[test]
fn a_change_without_a_text_falls_back_to_the_unified_diff() {
    let (mut h, repository) = harness(false);
    repository.borrow_mut().status = [CLEAN, "1 .M N... 1 1 1 a a sub\0"].concat();
    touch(&mut h);
    go_to(&mut h, "sub");
    h.keys("Enter");
    assert_eq!(buffer_name(&h), "*Git Diff*");
}

#[test]
fn a_message_is_written_in_a_buffer() {
    let (mut h, repository) = harness(true);
    h.keys("c");
    assert_eq!(buffer_name(&h), "*Git Commit*");
    assert!(h.editor.accepts_text());
    assert!(panel(&h).is_some(), "何を記録するか見えたまま書ける");
    assert_eq!(bottom(&h), "Commit 3 files on main: type a message");
    let actions = shown(&h).mode_line.actions;
    let expected = [
        ("git-commit-finish", "C-c C-c Commit"),
        ("git-commit-and-push", "C-c C-p Commit & push"),
        ("git-commit-cancel", "C-c C-k Cancel"),
    ];
    assert_eq!(actions, expected.map(|(command, text)| (command, text.to_owned())));
    h.keys("C-c C-c");
    assert_eq!(bottom(&h), "Type a message first");
    h.type_text("feat: 三");
    h.keys("C-c C-p");
    let expected = [Operation::Commit { message: "feat: 三".into() }, Operation::Push { publish: None }];
    assert_eq!(repository.borrow().written, expected);
    assert_eq!((buffer_name(&h).as_str(), bottom(&h).as_str()), ("Git", "Pushed"));
}

/// コミットに入るのは、ディスクにあるものだけ。
#[test]
fn unsaved_files_are_offered_to_be_saved_before_a_commit() {
    let edited = || {
        let (mut h, repository) = harness(true);
        h.command("find-file").type_text("src/one.rs").keys("Enter");
        h.type_text("5").keys("C-c g");
        (h, repository)
    };
    for (answer, saved) in [("y", true), ("n", false)] {
        let (mut h, _) = edited();
        h.keys("c");
        assert_eq!(bottom(&h), "Save one.rs first, so that the commit has the changes? (y or n) ");
        h.keys(answer);
        assert_eq!(h.disk("src/one.rs").contains('5'), saved);
        assert_eq!(buffer_name(&h), "*Git Commit*");
    }
}

/// 尋ねている間に別の保管庫が出ても、保存するかを尋ねるのは、頼んだ保管庫のファイル。
#[test]
fn the_files_to_save_are_of_the_repository_that_was_asked_about() {
    let (mut h, _) = harness(false);
    h.open("other/b.rs", "|");
    h.type_text("6");
    h.command("find-file").type_text(&root().join("src/one.rs").to_string_lossy()).keys("Enter");
    h.type_text("5").keys("C-c g c");
    assert!(bottom(&h).starts_with("Trust "), "{}", bottom(&h));
    h.inner_tree = Some(root().join("other"));
    h.open("other/c.rs", "|");
    touch(&mut h);
    h.keys("y");
    assert!(bottom(&h).starts_with("Save one.rs, b.rs first"), "{}", bottom(&h));
}

#[test]
fn a_failed_commit_keeps_the_message() {
    let (mut h, repository) = harness(true);
    repository.borrow_mut().fails = Some("error: hook".into());
    h.keys("c");
    h.type_text("x");
    h.keys("C-c C-c");
    assert_eq!((buffer_name(&h).as_str(), bottom(&h).as_str()), ("*Git Commit*", "error: hook"));
    h.keys("C-c g c");
    assert_eq!(h.state(), "x|", "続きから書ける");
    h.keys("C-c C-k");
    assert_eq!((buffer_name(&h).as_str(), bottom(&h).as_str()), ("Git", "Commit canceled"));
    assert_eq!(repository.borrow().written.len(), 1);
}

#[test]
fn writing_asks_for_trust_once() {
    let (mut h, repository) = harness(false);
    h.keys("s P");
    assert!(bottom(&h).starts_with("Trust "), "{}", bottom(&h));
    h.keys("n");
    assert_eq!(bottom(&h), "Not trusted: nothing was done");
    h.keys("P y");
    assert_eq!(repository.borrow().written, [Operation::Push { publish: None }]);
    assert_eq!(h.editor.settings().trusted_repositories, [root()]);
    h.keys("P");
    assert_eq!(repository.borrow().written.len(), 2, "もう尋ねない");
}

#[test]
fn a_repository_that_could_run_programs_is_not_read() {
    let (mut h, repository) = harness(false);
    h.keys("C-c g");
    repository.borrow_mut().refuses = Some("Not trusted: x".into());
    touch(&mut h);
    h.keys("C-c g");
    assert_eq!(lines(&h), ["Not trusted: x", "  Trust this repository"]);
    h.keys("P");
    assert_eq!(h.message(), "Not trusted: x", "できない訳を言う");
    h.keys("M-> Enter y");
    assert_eq!(h.editor.settings().trusted_repositories, [root()]);
    h.keys("C-c g");
    assert_eq!(lines(&h)[0], "  main|↑1");
}

#[test]
fn a_change_can_be_thrown_away() {
    let (mut h, repository) = harness(true);
    go_to(&mut h, "one.rs");
    h.keys("x");
    assert_eq!(bottom(&h), "Discard the changes of src/one.rs? (y or n) ");
    h.keys("n");
    assert!(repository.borrow().written.is_empty());
    h.keys("x y");
    assert_eq!(repository.borrow().written, [Operation::Restore { path: "src/one.rs".into() }]);
    go_to(&mut h, "test.txt");
    h.keys("x y");
    assert_eq!(repository.borrow().written.len(), 1, "git は使わない");
    assert!(!h.files.contains_key(&root().join("test.txt")));
    go_to(&mut h, "new.rs");
    h.files.insert(root().join("new.rs"), h.files[&root().join("src/one.rs")].clone());
    h.keys("x y");
    let forget = Operation::Forget { path: "new.rs".into(), from: None };
    assert_eq!(repository.borrow().written.last(), Some(&forget));
    assert!(!h.files.contains_key(&root().join("new.rs")), "記録から外して、ごみ箱へ");
}

#[test]
fn throwing_away_a_new_file_needs_no_trust() {
    let (mut h, _) = harness(false);
    h.keys("x");
    assert_eq!(bottom(&h), "Move test.txt to the trash? (y or n) ");
    h.keys("y");
    assert!(!h.files.contains_key(&root().join("test.txt")));
    assert!(h.editor.settings().trusted_repositories.is_empty());
}

#[test]
fn what_cannot_be_done_says_so() {
    let (mut h, repository) = harness(true);
    h.keys("s M-<");
    h.keys("x");
    assert_eq!(bottom(&h), "No changed file on this line");
    repository.borrow_mut().status = "# branch.oid 1\0# branch.head (detached)\0".into();
    h.keys("g c");
    assert_eq!(bottom(&h), "Nothing to commit");
    h.keys("P");
    assert_eq!(bottom(&h), "Not on a branch");
    h.keys("F");
    assert_eq!(bottom(&h), "This branch does not follow a remote branch");
    h.keys("t");
    h.type_text("v1");
    h.keys("Enter T");
    assert_eq!(repository.borrow().written, [Operation::Tag { name: "v1".into() }, Operation::PushTags]);
}

#[test]
fn history_is_read_again_only_when_it_moved() {
    let (mut h, repository) = harness(false);
    assert_eq!(repository.borrow().logs, 1);
    repository.borrow_mut().status = CLEAN.into();
    touch(&mut h);
    assert_eq!((lines(&h)[1].as_str(), repository.borrow().logs), ("▾ Changes|0", 1));
    repository.borrow_mut().status = CLEAN.replace("oid 1", "oid 2");
    touch(&mut h);
    assert_eq!(repository.borrow().logs, 2);
}

/// コミットの中身は変わらないので、ほかの記録をしても調べ直さない。読めなかったものだけを、また調べる。
#[test]
fn the_files_of_a_commit_are_read_once() {
    for is_slow in [false, true] {
        let (mut h, repository) = harness(true);
        repository.borrow_mut().is_slow = is_slow;
        go_to(&mut h, "feat: two");
        h.keys("Tab");
        let files = |h: &Harness| lines(h).iter().filter(|line| line.contains("one.rs")).count();
        assert_eq!(files(&h), if is_slow { 1 } else { 2 }, "{:?}", lines(&h));
        h.keys("g");
        assert_eq!(files(&h), 2, "{:?}", lines(&h));
        assert_eq!((repository.borrow().files, repository.borrow().logs), (1 + usize::from(is_slow), 2));
    }
}

#[test]
fn nothing_runs_while_hidden() {
    let (mut h, repository) = harness(false);
    h.keys("C-c g");
    repository.borrow_mut().status = CLEAN.replace("oid 1", "oid 2");
    touch(&mut h);
    assert_eq!(repository.borrow().logs, 1);
    let mut h = Harness::new("|test");
    h.keys("C-c g");
    assert_eq!(lines(&h), ["Not in a Git repository"]);
}

/// 保管庫の外のファイルを見ていれば、前の保管庫に記録したり送ったりしない。ファイルでないバッファでは、前のまま。
#[test]
fn a_file_outside_leaves_the_repository() {
    let (mut h, repository) = harness(true);
    let shown = lines(&h);
    h.keys("C-x o").command("scratch-buffer");
    assert_eq!(lines(&h), shown);
    let outside = root().with_file_name("elsewhere").join("a.txt");
    h.write(&outside.to_string_lossy(), "a");
    h.execute("find-file", &[&outside.to_string_lossy()]);
    assert_eq!(lines(&h), ["Not in a Git repository"]);
    focus(&mut h).keys("P c");
    assert!(
        repository.borrow().written.is_empty() && h.editor.buffers().all(|(_, b)| b.name != "*Git Commit*")
    );
    h.keys("C-x o");
    h.execute("switch-to-buffer", &["test.txt"]);
    assert_eq!((h.editor.buffer().name.as_str(), lines(&h)), ("test.txt", shown));
}

/// まだ調べているファイルも、同じ保管庫の中にあるなら、見ているものを消さない。
#[test]
fn a_file_being_looked_up_keeps_the_repository() {
    let (mut h, _) = harness(true);
    let shown = lines(&h);
    h.keys("C-x o");
    h.hold = true;
    h.execute("find-file", &["lib/two.rs"]);
    h.reply_once();
    assert!(h.editor.buffer().name == "two.rs" && !h.held.is_empty(), "開いたが、保管庫はまだ調べている");
    assert_eq!(lines(&h), shown, "同じ保管庫の中なら、調べている間も消えない");
    h.reply();
    assert_eq!(lines(&h), shown);
}

/// ネットワークの上のファイルは、保管庫を調べない。Windows のほかでは、`\\` はただの名前の一部。
#[cfg(windows)]
#[test]
fn a_file_not_looked_up_leaves_the_repository() {
    let (mut h, _) = harness(true);
    h.keys("C-x o");
    let far = r"\\server\share\a.txt";
    h.write(far, "a");
    h.execute("find-file", &[far]);
    assert_eq!((h.text().as_str(), lines(&h)), ("a", vec!["Not in a Git repository".to_owned()]));
}

/// ファイルでないものへ移っても、今のフォルダの保管庫には替わらない。
#[test]
fn a_buffer_without_a_file_keeps_the_repository() {
    let (mut h, _) = harness(true);
    let inner = root().join("inner");
    h.inner_tree = Some(inner.clone());
    h.open("inner/x.txt", "|");
    touch(&mut h);
    focus(&mut h).keys("P y C-x o").command("scratch-buffer");
    focus(&mut h).keys("P");
    assert_eq!(h.git_wrote, [inner.clone(), inner]);
}

/// 同じバッファのまま、ほかの所に保存し直しても、前の保管庫には送らない。
#[test]
fn a_file_written_elsewhere_leaves_the_repository() {
    let elsewhere = root().with_file_name("elsewhere").join("a.txt").display().to_string();
    // Windows のほかでは、`\\` はただの名前の一部
    let share = cfg!(windows).then(|| r"\\server\share\a.txt".to_owned());
    for far in share.into_iter().chain([elsewhere]) {
        let (mut h, repository) = harness(true);
        h.keys("C-x o").execute("write-file", &[&far]);
        assert_eq!((h.disk(&far), lines(&h)), ("test", vec!["Not in a Git repository".to_owned()]), "{far}");
        focus(&mut h).keys("P c");
        assert!(repository.borrow().written.is_empty(), "{far}");
    }
}

/// まだファイルでなかったものを、今のフォルダに保存したときも同じ。見ているフォルダは変わらない。
#[test]
fn a_new_file_outside_leaves_the_repository() {
    let (mut h, repository) = harness(true);
    let outside = root().with_file_name("elsewhere");
    h.write(&outside.join("other.txt").display().to_string(), "");
    h.keys("C-x o")
        .execute("set-current-directory", &[&outside.display().to_string()])
        .command("scratch-buffer");
    let shown = lines(&h);
    assert_ne!(shown, ["Not in a Git repository"]);
    h.execute("write-file", &["new.txt"]);
    assert!(h.files.contains_key(&outside.join("new.txt")), "{:?}", h.files.keys());
    assert_eq!(lines(&h), ["Not in a Git repository"]);
    focus(&mut h).keys("P c");
    assert!(repository.borrow().written.is_empty());
}

/// 消したことを記録した後に比べ直すと、両側とも空になる。git がほかの訳で答えなければ、そのまま訳を出す。
#[test]
fn comparing_again_follows_a_commit_of_a_removal() {
    let (mut h, repository) = harness(true);
    repository.borrow_mut().status = [CLEAN, "1 .D N... 1 1 1 a a src/one.rs\0"].concat();
    touch(&mut h);
    go_to(&mut h, "one.rs");
    h.keys("Enter");
    assert_eq!((sides(&h)[0].1.as_str(), sides(&h)[1].1.as_str()), ("1\n3\n4", ""));
    repository.borrow_mut().breaks = Some("fatal: busy".into());
    h.keys("g");
    assert_eq!((sides(&h)[0].1.as_str(), h.message()), ("1\n3\n4", "fatal: busy"));
    repository.borrow_mut().breaks = Some("fatal: path 'src/one.rs' does not exist in 'HEAD'".into());
    h.keys("g");
    assert_eq!((sides(&h)[0].1.as_str(), h.keys("n").message()), ("", "No differences"));
}

/// 比べている間に、足したファイルや名前を変えたファイルを記録しても、比べ直せば違いは無くなる。
#[test]
fn comparing_again_follows_a_commit_of_any_change() {
    for status in ["1 A. N... 1 1 1 a a src/one.rs\0", "2 R. N... 1 1 1 a a R100 src/one.rs\0old.rs\0"] {
        let (mut h, repository) = harness(true);
        repository.borrow_mut().status = [CLEAN, status].concat();
        repository.borrow_mut().is_unborn = true;
        touch(&mut h);
        go_to(&mut h, "one.rs");
        h.keys("Enter g");
        let left = |h: &Harness| sides(h)[0].1.clone();
        let old = if status.starts_with('1') { "" } else { "before" };
        assert_eq!((left(&h).as_str(), h.message().contains("fatal")), (old, false), "{status}");
        repository.borrow_mut().is_unborn = false;
        repository.borrow_mut().head = Some("1\n2\n3\n4".into());
        h.keys("g");
        assert_eq!((left(&h).as_str(), h.keys("n").message()), ("1\n2\n3\n4", "No differences"), "{status}");
    }
}

/// 続けて比べ直したら、後の答えだけを使う。待っている間にやめたら、何も開かない。
#[test]
fn only_the_last_committed_side_is_used() {
    let compared = || {
        let (mut h, repository) = harness(true);
        go_to(&mut h, "one.rs");
        h.keys("Enter");
        (h, repository)
    };
    let (mut h, repository) = compared();
    h.hold = true;
    h.keys("g");
    let first = std::mem::take(&mut h.held);
    assert!(!first.is_empty(), "確かめたことになっていない");
    h.keys("g");
    let last = std::mem::replace(&mut h.held, first);
    repository.borrow_mut().head = Some("late".into());
    h.reply_once();
    repository.borrow_mut().head = Some("new".into());
    h.held = last;
    h.reply();
    assert_eq!(sides(&h)[0].1, "new");

    let (mut h, _) = compared();
    h.hold = true;
    h.keys("g q");
    let before = (sides(&h), h.message().to_owned());
    h.reply();
    assert_eq!((sides(&h), h.message().to_owned()), before);
}

/// 別の所で記録した後に比べ直すと、記録してある側も読み直す。
#[test]
fn comparing_again_asks_git_again() {
    let (mut h, repository) = harness(true);
    go_to(&mut h, "one.rs");
    h.keys("Enter");
    let old = |h: &Harness| {
        h.editor.buffers().find(|(_, b)| b.name.contains("<HEAD>")).map(|(_, b)| b.text().to_string())
    };
    assert_eq!(old(&h).as_deref(), Some("1\n3\n4"));
    repository.borrow_mut().head = Some("1\n2\n3\n4".into());
    h.keys("g");
    assert_eq!(old(&h).as_deref(), Some("1\n2\n3\n4"));
    assert_eq!(h.keys("n").message(), "No differences");
}

/// 記録した後に見ている所が替わっても、送るのは記録した保管庫。
#[test]
fn a_commit_goes_to_the_repository_it_was_written_for() {
    let (mut h, repository) = harness(true);
    let inner = root().join("inner");
    h.inner_tree = Some(inner.clone());
    h.keys("c");
    h.type_text("one");
    h.keys("C-x o");
    h.open("inner/x.txt", "|");
    assert_eq!(h.editor.buffer().name, "x.txt");
    h.keys("C-x b").type_text("*Git Commit*").keys("Enter C-c C-p");
    let expected = [Operation::Commit { message: "one".into() }, Operation::Push { publish: None }];
    assert_eq!(repository.borrow().written, expected);
    assert_eq!(h.git_wrote, [root(), root()]);
}

#[test]
fn each_repository_has_its_own_message() {
    let (mut h, repository) = harness(true);
    let inner = root().join("inner");
    h.inner_tree = Some(inner.clone());
    h.keys("c");
    h.type_text("one");
    h.open("inner/x.txt", "|");
    touch(&mut h);
    if panel(&h).is_some() {
        h.command("toggle-git-sidebar");
    }
    h.command("toggle-git-sidebar");
    h.keys("c y");
    assert_ne!(h.text(), "one", "前の保管庫の説明ではない");
    h.keys("C-x b").type_text("*Git Commit*").keys("Enter C-c C-k");
    assert!(repository.borrow().written.is_empty());
}

/// 尋ねている間に一覧が変わっても、尋ねたファイルに手を付ける。
#[test]
fn an_answer_is_about_the_file_that_was_asked() {
    let (mut h, repository) = harness(true);
    go_to(&mut h, "one.rs");
    h.keys("x");
    let changed = "1 .M N... 1 1 1 a a aaa.rs\u{0}1 .M N... 1 1 1 a a bbb.rs\0";
    repository.borrow_mut().status = [CLEAN, changed].concat();
    touch(&mut h);
    assert_eq!(bottom(&h), "Discard the changes of src/one.rs? (y or n) ");
    assert_eq!(line(&h).split(' ').next(), Some("bbb.rs"));
    h.keys("y");
    assert_eq!(repository.borrow().written, [Operation::Restore { path: "src/one.rs".into() }]);
}

#[test]
fn taking_back_a_rename_names_both_files() {
    let (mut h, repository) = harness(true);
    let renamed = "2 R. N... 1 1 1 a a R100 new.rs\0old.rs\0";
    repository.borrow_mut().status = [CLEAN, renamed].concat();
    touch(&mut h);
    go_to(&mut h, "new.rs");
    h.keys("x");
    assert_eq!(bottom(&h), "Put old.rs back and move new.rs to the trash? (y or n) ");
    h.keys("y");
    let forget = Operation::Forget { path: "new.rs".into(), from: Some("old.rs".into()) };
    assert_eq!(repository.borrow().written, [forget]);
}

/// 名前を変えてから消したファイルは、もう無い。元の名前を戻すだけにする。
#[test]
fn taking_back_a_renamed_file_that_is_gone_moves_nothing_to_the_trash() {
    let (mut h, repository) = harness(true);
    let gone = "2 RD N... 1 1 0 a a R100 new.rs\0old.rs\0";
    repository.borrow_mut().status = [CLEAN, gone].concat();
    touch(&mut h);
    go_to(&mut h, "new.rs");
    h.keys("x");
    assert_eq!(bottom(&h), "Put old.rs back? (y or n) ");
    h.keys("y");
    let forget = Operation::Forget { path: "new.rs".into(), from: Some("old.rs".into()) };
    assert_eq!(repository.borrow().written, [forget]);
    assert_eq!(bottom(&h), "Discarded the changes of new.rs");
}

/// 差分を待つ間に打ったキーが、見ていたファイルに入らない。
#[test]
fn keys_typed_before_a_diff_arrives_stay_out_of_the_text() {
    let (mut h, _) = harness(false);
    go_to(&mut h, "one.rs");
    h.hold = true;
    h.keys("Enter k z");
    assert!(panel(&h).expect("panel").is_active);
    h.reply();
    assert_eq!(buffer_name(&h), "one.rs");
    assert!(h.editor.buffers().all(|(_, b)| !b.is_modified()));
}

/// 待つ間にほかのサイドバーへ移っていたら、そこで打っている人から画面を奪わない。
#[test]
fn a_diff_does_not_take_the_screen_from_another_sidebar() {
    let shown = |h: &Harness| h.frame().windows.into_iter().find(|w| !w.is_panel).expect("a pane").buffer;
    type Leave = fn(&mut Harness);
    let leaves: [Leave; 2] = [|h| _ = h.command("toggle-agent-sidebar"), |h| _ = h.keys("C-s")];
    for (n, leave) in leaves.into_iter().enumerate() {
        let (mut h, _) = harness(false);
        go_to(&mut h, "one.rs");
        h.hold = true;
        h.keys("Space");
        leave(&mut h);
        let before = (h.window(), shown(&h));
        h.reply();
        assert_eq!((h.window(), shown(&h)), before, "{n}");
    }
}

#[test]
fn quitting_waits_for_git() {
    let (mut h, repository) = harness(true);
    h.hold = true;
    h.keys("P C-x C-c");
    assert!(!h.has_quit() && repository.borrow().written.is_empty());
    assert_eq!(bottom(&h), "Waiting for Git to finish… (M-x git-stop to stop it)");
    let is_stop = |e: &editor::Effect| matches!(e, editor::Effect::Cancel(_));
    h.effects.retain(|e| !is_stop(e));
    h.command("git-stop");
    assert_eq!(h.effects.iter().filter(|e| is_stop(e)).count(), 1);
    assert!(!h.has_quit(), "終わったと分かるまで待つ");
    h.reply();
    assert!(h.has_quit());
    h.command("git-stop");
    assert_eq!(bottom(&h), "Git is not running");
}

/// 送れなかったのに終えると、送れたと思ったままになる。
#[test]
fn a_failure_of_git_is_told_instead_of_quitting() {
    let (mut h, repository) = harness(true);
    h.hold = true;
    h.keys("P C-x C-c");
    repository.borrow_mut().fails = Some("rejected".into());
    h.reply();
    assert_eq!((h.has_quit(), bottom(&h).as_str()), (false, "rejected"));
}

/// 起動しただけの `*scratch*` からでも、起動したフォルダの保管庫が見える。
#[test]
fn the_repository_is_found_without_a_file() {
    let mut h = Harness::default();
    let repository = Shared::default();
    repository.borrow_mut().status = [CLEAN, CHANGED].concat();
    h.git = Some(Box::new(move |operation, is_trusted| answer(&repository, operation, is_trusted)));
    h.keys("C-c g");
    assert_eq!(lines(&h)[0], "  main|↑1");
}

#[test]
fn pulling_reads_the_repository_again() {
    let (mut h, repository) = harness(true);
    let logs = repository.borrow().logs;
    repository.borrow_mut().status = CLEAN.replace(".oid 1", ".oid 2");
    h.keys("F");
    assert_eq!(
        (repository.borrow().written.as_slice(), bottom(&h).as_str()),
        ([Operation::Pull].as_slice(), "Pulled")
    );
    assert!(repository.borrow().logs > logs);
    assert_eq!(lines(&h).len(), 5, "{:?}", lines(&h));
}

#[test]
fn moving_between_changes_stops_at_the_ends() {
    let (mut h, _) = harness(false);
    go_to(&mut h, "one.rs");
    h.keys("Space C-x o p");
    assert_eq!(h.message(), "No more changes");
    h.keys("n n n");
    assert_eq!(h.message(), "No more changes");
    assert!(h.state().contains("\n|@@ -9"));
}

/// 記録している間に書き出したら、もう説明のバッファではない。
#[test]
fn a_message_saved_as_a_file_meanwhile_is_kept() {
    let (mut h, _) = harness(true);
    h.keys("c");
    h.type_text("notes");
    h.hold = true;
    h.keys("C-c C-c");
    h.hold = false;
    h.execute("write-file", &[&root().join("notes.txt").to_string_lossy()]);
    h.type_text("!");
    h.reply();
    assert_eq!(
        (buffer_name(&h).as_str(), h.text().as_str(), bottom(&h).as_str()),
        ("notes.txt", "notes!", "Committed")
    );
}

/// 役割は描く側へ渡すだけで、行の文字は変えない。
#[test]
fn rows_tell_their_roles() {
    let (mut h, _) = harness(true);
    go_to(&mut h, "Changes");
    let rows = panel(&h).expect("panel").rows;
    let item = |start: &str| {
        let row = rows.iter().find(|r| r.text.trim_start_matches(['▸', '▾', ' ']).starts_with(start));
        row.expect(start).item.expect("an item")
    };
    assert_eq!((item("Changes").role, item("Changes").is_count), (Role::Heading, true));
    assert_eq!((item("History").role, item("History").is_count), (Role::Heading, false), "数を言わない");
    assert_eq!(item("one.rs"), RowItem { role: Role::File(FileKind::Code), is_count: false });
    assert_eq!(rows[0].item.expect("branch").role, Role::Plain);
}

/// 説明の行も深さを持つので、縦の線が途切れない。
#[test]
fn notes_have_a_depth() {
    let (mut h, repository) = harness(true);
    repository.borrow_mut().status = "# branch.oid (initial)\0# branch.head main\0".into();
    touch(&mut h);
    let rows = panel(&h).expect("panel").rows;
    let note = rows.iter().find(|r| r.text.contains("No commits yet")).expect("a note");
    assert!(note.item.is_none() && note.depth == 1);
}

/// 記録から外した後、ごみ箱へ移し終えるまで待つ。
#[test]
fn quitting_waits_for_the_trash() {
    let (mut h, repository) = harness(true);
    repository.borrow_mut().status = [CLEAN, "1 A. N... 0 1 1 0 a new.rs\0"].concat();
    h.write("new.rs", "x");
    touch(&mut h);
    go_to(&mut h, "new.rs");
    h.hold = true;
    h.keys("x y C-x C-c");
    h.reply_once();
    assert_eq!((h.has_quit(), bottom(&h).as_str()), (false, "Waiting for the trash…"));
    h.reply();
    assert!(h.has_quit() && !h.files.contains_key(&root().join("new.rs")));
}

/// 変換している途中には差分が画面を取り上げず、確定か取り消しの後に出る。
#[test]
fn a_diff_waits_for_the_end_of_a_conversion() {
    for keys in ["Enter", "Space"] {
        let (mut h, _) = harness(false);
        go_to(&mut h, "one.rs");
        let texts = |h: &Harness| {
            let rows = |w: &WindowFrame| w.rows.iter().map(|row| row.text.clone()).collect::<Vec<_>>();
            h.frame().windows.iter().filter(|w| !w.is_panel).map(rows).collect::<Vec<_>>()
        };
        let before = texts(&h);
        h.hold = true;
        h.keys(keys);
        let preedit = |text: &str| Input::Preedit(Preedit { text: text.into(), ..Preedit::default() });
        let _ = h.send(preedit("にほん"));
        h.reply();
        assert_eq!(texts(&h), before, "{keys}");
        let _ = h.send(preedit(""));
        h.elapse();
        assert_ne!(texts(&h), before, "{keys}");
    }
}

/// 尋ねている間に別の保管庫が出ても、尋ねていない方は信頼しないし、書き換えもしない。
#[test]
fn only_the_repository_that_was_asked_about_is_trusted() {
    for key in ["P", "c", "t", "F"] {
        let (mut h, repository) = harness(false);
        h.keys(key);
        assert!(bottom(&h).starts_with("Trust "), "{key}: {}", bottom(&h));
        let other = root().join("other");
        h.inner_tree = Some(other.clone());
        h.open("other/b.rs", "|");
        h.command("toggle-git-sidebar").command("toggle-git-sidebar");
        h.keys("y");
        assert!(!h.editor.settings().trusted_repositories.contains(&other), "{key}");
        assert!(repository.borrow().written.is_empty(), "{key}");
    }
}

/// 1 つの操作が済むまで、次は受けない。
#[test]
fn one_operation_runs_at_a_time() {
    let (mut h, repository) = harness(true);
    h.hold = true;
    h.keys("P F");
    assert_eq!(bottom(&h), "Pushing…");
    h.keys("c");
    assert_eq!(bottom(&h), "Pushing…");
    h.reply();
    assert_eq!(repository.borrow().written, [Operation::Push { publish: None }]);
    assert_eq!(bottom(&h), "Pushed");
}

/// 記録は済み、送るのだけ失敗したら、説明は閉じて訳を言う。
#[test]
fn a_failed_push_after_a_commit_is_told() {
    let (mut h, repository) = harness(true);
    h.keys("c").type_text("x");
    h.hold = true;
    h.keys("C-c C-p");
    h.reply_once();
    repository.borrow_mut().fails = Some("fatal: no remote".into());
    h.reply();
    assert_eq!((buffer_name(&h).as_str(), bottom(&h).as_str()), ("Git", "fatal: no remote"));
    let expected = [Operation::Commit { message: "x".into() }, Operation::Push { publish: None }];
    assert_eq!(repository.borrow().written, expected);
}

/// 送り先の決まっていないブランチは、送り先を作って送る。
#[test]
fn a_new_branch_is_published() {
    let (mut h, repository) = harness(true);
    repository.borrow_mut().status = "# branch.oid 1\0# branch.head topic/あ\0".into();
    h.keys("g P");
    assert_eq!(repository.borrow().written, [Operation::Push { publish: Some("topic/あ".into()) }]);
}

/// 記録が済んだとき、ほかのペインで打っていれば、そこに居る。
#[test]
fn finishing_a_commit_does_not_take_the_cursor() {
    let (mut h, _) = harness(true);
    h.keys("c").type_text("x");
    h.hold = true;
    h.keys("C-c C-c").execute("switch-to-buffer", &["test.txt"]);
    h.type_text("typed");
    h.reply();
    assert_eq!((buffer_name(&h).as_str(), h.state().as_str()), ("test.txt", "typed|test"));

    // 待つ間に打ち足した文字は、記録に入っていない。黙って捨てない
    let (mut h, _) = harness(true);
    h.keys("c").type_text("x");
    h.hold = true;
    h.keys("C-c C-c").type_text(" more");
    h.reply();
    assert_eq!((buffer_name(&h).as_str(), h.state().as_str()), ("*Git Commit*", "x more|"));
}

/// 多すぎて並べないものがあれば、その数を言う。
#[test]
fn files_that_are_not_listed_are_counted() {
    let (mut h, repository) = harness(true);
    repository.borrow_mut().extra = CHANGES_MAX + 2;
    go_to(&mut h, "feat: two");
    h.keys("l");
    h.keys("M->");
    assert!(h.editor.buffer().text().to_string().contains("… and 3 more"), "{}", h.editor.buffer().text());
    repository.borrow_mut().status =
        CLEAN.to_owned() + &(0..CHANGES_MAX + 7).map(|n| format!("? {n}.txt\0")).collect::<String>();
    h.keys("g");
    assert!(h.editor.buffer().text().to_string().contains("… and 7 more"));
}

/// 大文字と小文字を区別しない OS では、違う書き方で開いても同じ保管庫。書きかけの説明を 2 つにしない。
#[test]
fn a_repository_has_one_message_however_it_is_written() {
    for (ignores, expected) in [(true, 1), (false, 2)] {
        let settings = Settings {
            trusted_repositories: ["inner", "INNER"].map(|name| root().join(name)).to_vec(),
            ..Settings::default()
        };
        let mut h = Harness::with_environment(settings, |env| env.ignore_path_case = ignores);
        let repository = Shared::default();
        repository.borrow_mut().status = [CLEAN, CHANGED].concat();
        h.git = Some(Box::new(move |operation, is_trusted| answer(&repository, operation, is_trusted)));
        for (name, file) in [("inner", "a.txt"), ("INNER", "b.txt")] {
            h.inner_tree = Some(root().join(name));
            h.open(&format!("{name}/{file}"), "|");
            touch(&mut h);
            while buffer_name(&h) != "Git" {
                h.command("toggle-git-sidebar");
            }
            h.keys("c");
            assert!(buffer_name(&h).starts_with("*Git Commit*"), "{ignores} {name}: {}", bottom(&h));
        }
        let count = h.editor.buffers().filter(|(_, b)| b.name.starts_with("*Git Commit*")).count();
        assert_eq!(count, expected, "{ignores}");
        h.type_text("x").keys("C-c C-c");
        assert_eq!(h.git_wrote, [root().join("INNER")], "今見ている様子から送る");
    }
}

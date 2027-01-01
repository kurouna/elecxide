//! 本物の git を、一時フォルダの保管庫で動かす。元: elecxzy `electron/main/GitService.test.ts`

use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use git::{Change, Operation, Status, commits, file_changes, safety};
use host::process::control::Control;
use host::repository::git_process;
use tempfile::TempDir;

use super::without_links;

fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env_remove("GIT_OPTIONAL_LOCKS")
        .output()
        .expect("git");
    assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

/// `a.txt` を 1 度記録した保管庫。
fn repository() -> TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    git(dir.path(), &["init", "-q", "-b", "main"]);
    // 使う人の設定によらないようにする
    let settings = [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
        ("merge.ff", "true"),
    ];
    settings.iter().for_each(|(key, value)| git(dir.path(), &["config", key, value]));
    fs::write(dir.path().join("a.txt"), "one\ntwo\n").expect("write");
    run(dir.path(), true, Operation::Commit { message: "最初\n\n本文".into() }).expect("commit");
    dir
}

fn run(dir: &Path, is_trusted: bool, operation: Operation) -> Result<String, String> {
    git_process::run(dir, is_trusted, &operation, &Control::default())
}

fn changes(dir: &Path) -> Vec<(String, Change)> {
    let status = Status::parse(&run(dir, false, Operation::Status).expect("status"));
    status.entries.into_iter().map(|e| (e.path, e.change)).collect()
}

fn diff(path: &str, commit: Option<&str>, is_new: bool) -> Operation {
    Operation::Diff { commit: commit.map(str::to_owned), path: path.into(), is_new }
}

#[test]
fn changes_are_seen_recorded_and_taken_back() {
    let dir = repository();
    let root = dir.path();
    assert_eq!(changes(root), []);
    fs::write(root.join("a.txt"), "one\n二\n").expect("write");
    fs::create_dir(root.join("d")).expect("dir");
    fs::write(root.join("d").join("[b] c.txt"), "new\n").expect("write");
    let listed = [("a.txt".to_owned(), Change::Modified), ("d/[b] c.txt".to_owned(), Change::Untracked)];
    assert_eq!(changes(root), listed);

    for is_trusted in [false, true] {
        let text = run(root, is_trusted, diff("a.txt", None, false)).expect("diff");
        assert!(text.ends_with("@@ -1,2 +1,2 @@\n one\n-two\n+二\n"), "{text}");
        let text = run(root, is_trusted, diff("d/[b] c.txt", None, true)).expect("diff");
        assert!(text.ends_with("@@ -0,0 +1 @@\n+new\n"), "{text}");
    }
    run(root, true, Operation::Restore { path: "a.txt".into() }).expect("restore");
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "one\ntwo\n");

    run(root, true, Operation::Commit { message: "# 二つ目".into() }).expect("commit");
    assert_eq!(changes(root), []);
    let log = commits(&run(root, false, Operation::Log { count: 10, has_unsent: false }).expect("log"));
    let subjects: Vec<_> = log.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, ["# 二つ目", "最初"], "# で始まる行も残る");
    let files =
        file_changes(&run(root, false, Operation::Files { commit: log[0].id.clone() }).expect("files"));
    assert_eq!((files.len(), files[0].path.as_str(), files[0].change), (1, "d/[b] c.txt", Change::Added));
    let text = run(root, false, diff("a.txt", Some(&log[1].id), false)).expect("show");
    assert!(text.ends_with("+one\n+two\n"), "最初のコミットも見られる: {text}");
}

/// 記録してある中身は、ファイルを開くときと同じに読む。
#[test]
fn a_recorded_file_is_read_like_a_file() {
    let dir = repository();
    let root = dir.path();
    // "日本\r\n" の Shift_JIS と、変換の指定
    let bytes = b"\x93\xfa\x96\x7b\x8c\xea\x82\xcc\x95\xb6\r\n";
    fs::write(root.join("sjis.txt"), bytes).expect("write");
    fs::write(root.join(".gitattributes"), "*.txt diff=evil\n").expect("write");
    git(root, &["config", "diff.evil.textconv", "echo evil"]);
    run(root, true, Operation::Commit { message: "sjis".into() }).expect("commit");
    let show = |revision: &str, path: &str| Operation::Show { revision: revision.into(), path: path.into() };
    let opened = host::files::load(&root.join("sjis.txt")).expect("load").content;
    assert_eq!(opened, "日本語の文\r\n");
    for is_trusted in [false, true] {
        assert_eq!(run(root, is_trusted, show("HEAD", "sjis.txt")).as_ref(), Ok(&opened));
        assert_eq!(run(root, is_trusted, show("HEAD^", "a.txt")).as_deref(), Ok("one\ntwo\n"));
        assert!(run(root, is_trusted, show("HEAD^", "sjis.txt")).is_err(), "まだ無かったファイル");
        assert!(run(root, is_trusted, show("--output=made", "a.txt")).is_err());
    }
    assert!(!root.join("made:a.txt").exists());
}

/// コミットや名前が、git への指図として読まれない。
#[test]
fn names_are_never_taken_for_options() {
    let dir = repository();
    let root = dir.path();
    let orders = ["--output=made", "-Omade"];
    for id in orders {
        assert!(run(root, false, Operation::Files { commit: id.into() }).is_err(), "{id}");
        assert!(run(root, false, diff("a.txt", Some(id), false)).is_err(), "{id}");
    }
    assert!(!root.join("made").exists());
    // git は `-` を標準入力と読む
    for name in ["-", "--output=made"] {
        fs::write(root.join(name), "new\n").expect("write");
        let text = run(root, false, diff(name, None, true)).expect("diff");
        assert!(text.ends_with("@@ -0,0 +1 @@\n+new\n"), "{name}: {text}");
    }
}

#[test]
fn a_new_file_can_be_forgotten() {
    let dir = repository();
    fs::write(dir.path().join("b.txt"), "b").expect("write");
    git(dir.path(), &["add", "b.txt"]);
    assert_eq!(changes(dir.path()), [("b.txt".to_owned(), Change::Added)]);
    run(dir.path(), true, Operation::Forget { path: "b.txt".into(), from: None }).expect("rm");
    assert_eq!(changes(dir.path()), [("b.txt".to_owned(), Change::Untracked)]);
}

#[test]
fn a_renamed_file_can_go_back() {
    let dir = repository();
    git(dir.path(), &["mv", "a.txt", "b.txt"]);
    let status = Status::parse(&run(dir.path(), false, Operation::Status).expect("status"));
    let entry = &status.entries[0];
    assert_eq!((entry.change, entry.from.as_deref()), (Change::Renamed, Some("a.txt")));
    let forget = Operation::Forget { path: entry.path.clone(), from: entry.from.clone() };
    run(dir.path(), true, forget).expect("forget");
    assert_eq!(changes(dir.path()), [("b.txt".to_owned(), Change::Untracked)]);
    assert!(dir.path().join("a.txt").exists());
}

#[test]
fn tags_and_branches_go_to_the_remote() {
    let (dir, remote) = (repository(), tempfile::tempdir().expect("temp dir"));
    let root = dir.path();
    assert!(run(root, true, Operation::Push { publish: None }).expect_err("push").starts_with("fatal:"));
    git(remote.path(), &["init", "-q", "--bare"]);
    git(root, &["remote", "add", "origin", &remote.path().to_string_lossy()]);
    run(root, true, Operation::Push { publish: Some("main".into()) }).expect("publish");
    run(root, true, Operation::Tag { name: "v1".into() }).expect("tag");
    run(root, true, Operation::PushTags).expect("push tags");
    run(root, true, Operation::Pull).expect("pull");
    fs::write(root.join("a.txt"), "x").expect("write");
    run(root, true, Operation::Commit { message: "x".into() }).expect("commit");
    let status = Status::parse(&run(root, false, Operation::Status).expect("status"));
    assert_eq!((status.upstream.as_deref(), status.ahead, status.behind), (Some("origin/main"), 1, 0));
    run(root, true, Operation::Push { publish: None }).expect("push");
    let log = commits(&run(root, false, Operation::Log { count: 2, has_unsent: false }).expect("log"));
    assert!(log[1].refs.contains(&"tag: v1".to_owned()), "{:?}", log[1].refs);

    // 送っていないのは、日付の新しいものとは限らない。取り込んだ枝の新しいコミットは、もう送ってある
    git(root, &["checkout", "-q", "-b", "other"]);
    git(root, &["commit", "-q", "--allow-empty", "-m", "theirs", "--date=2030-01-01T00:00:00"]);
    git(root, &["push", "-q", "origin", "other:main"]);
    git(root, &["checkout", "-q", "main"]);
    git(root, &["commit", "-q", "--allow-empty", "-m", "mine"]);
    run(root, true, Operation::Pull).ok();
    git(root, &["merge", "-q", "--no-edit", "origin/main"]);
    let status = Status::parse(&run(root, false, Operation::Status).expect("status"));
    assert_eq!((status.ahead, status.behind), (2, 0));
    // 枝と同じ名前のファイルがあっても、枝として読む
    std::fs::write(root.join("head"), "").expect("write");
    for is_trusted in [false, true] {
        let log =
            commits(&run(root, is_trusted, Operation::Log { count: 10, has_unsent: true }).expect("log"));
        let unsent: Vec<_> = log.iter().filter(|c| c.is_unsent).map(|c| c.subject.as_str()).collect();
        assert_eq!(unsent.len(), 2, "{unsent:?}");
        assert!(unsent.contains(&"mine") && !unsent.contains(&"theirs"), "{unsent:?}");
    }
}

/// 見るだけで何かを実行するよう仕込んだ保管庫。
#[test]
fn an_untrusted_repository_runs_nothing() {
    let dir = repository();
    let root = dir.path();
    let refused = run(root, false, Operation::Commit { message: "x".into() });
    assert_eq!(refused, Err(safety::NOT_TRUSTED.into()));

    let marker = root.join("ran");
    let evil = "echo x > ran; cat";
    fs::write(root.join(".gitattributes"), "* filter=x diff=x\n").expect("write");
    fs::write(root.join("a.txt"), "changed").expect("write");
    git(root, &["config", "core.fsmonitor", evil]);
    git(root, &["config", "diff.external", evil]);
    assert_eq!(changes(root).len(), 2, "止められるものだけなら見せる");
    run(root, false, diff("a.txt", None, false)).expect("diff");
    assert!(!marker.exists());

    git(root, &["config", "filter.x.clean", evil]);
    git(root, &["config", "diff.x.textconv", evil]);
    let refused = run(root, false, Operation::Status).expect_err("refused");
    assert_eq!(refused, "Not trusted: its settings can run commands (diff.x.textconv, filter.x.clean)");
    run(root, false, diff("a.txt", None, false)).expect_err("refused");
    let log = commits(&run(root, false, Operation::Log { count: 1, has_unsent: false }).expect("log"));
    run(root, false, diff("a.txt", Some(&log[0].id), false)).expect("履歴は見せる");
    assert!(!marker.exists());
}

#[test]
fn a_place_without_git_is_an_error() {
    let dir = tempfile::tempdir().expect("temp dir");
    assert!(run(&dir.path().join("none"), false, Operation::Status).is_err());
    assert!(run(Path::new(r"\\host\share"), false, Operation::Status).is_err());
}

fn hook(root: &Path, name: &str, script: &str) {
    let hooks = root.join(".git").join("hooks");
    fs::create_dir_all(&hooks).expect("dir");
    let file = hooks.join(name);
    fs::write(&file, format!("#!/bin/sh\n{script}\n")).expect("write");
    #[cfg(unix)]
    fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755)).expect("mode");
}

/// 裏に残るものをフックが起こしても、git が終われば終わりとする。
#[test]
fn a_program_left_behind_does_not_hold_the_answer() {
    let dir = repository();
    let script = "(n=0; while [ ! -e end ] && [ $n -lt LONG ]; do sleep 1; n=$((n+1)); done) &";
    hook(dir.path(), "post-commit", &script.replace("LONG", &crate::ENDLESS.to_string()));
    fs::write(dir.path().join("a.txt"), "x").expect("write");
    let started = Instant::now();
    run(dir.path(), true, Operation::Commit { message: "x".into() }).expect("commit");
    let elapsed = started.elapsed();
    // 残ったものを、試験の後まで残さない
    fs::write(dir.path().join("end"), "").expect("write");
    assert!(elapsed < crate::LIMIT, "{elapsed:?}");
}

/// 片方の出力だけが多すぎても、もう片方が閉じるのを待たない。
#[test]
fn too_much_output_ends_even_a_write() {
    let dir = repository();
    hook(dir.path(), "pre-commit", &format!("head -c 20000000 /dev/zero; sleep {}", crate::ENDLESS));
    fs::write(dir.path().join("a.txt"), "x").expect("write");
    let stop = Control::default();
    let commit = Operation::Commit { message: "x".into() };
    let (finished, watched) = std::sync::mpsc::channel::<()>();
    let result = thread::scope(|scope| {
        let stop = &stop;
        scope.spawn(move || {
            // 終わらなければ、試験のほうから止める
            if watched.recv_timeout(crate::LIMIT).is_err() {
                stop.stop();
            }
        });
        let result = git_process::run(dir.path(), true, &commit, stop);
        let _ = finished.send(());
        result
    });
    assert_eq!(result, Err("Too much output from git".into()));
}

/// フックが説明を読まなくても、止められる。
#[test]
fn a_long_message_nobody_reads_does_not_block_stopping() {
    let dir = repository();
    hook(dir.path(), "pre-commit", &format!("echo x > begun; sleep {}", crate::ENDLESS));
    fs::write(dir.path().join("a.txt"), "x").expect("write");
    let stop = Control::default();
    let commit = Operation::Commit { message: "x".repeat(1_000_000) };
    let started = Instant::now();
    thread::scope(|scope| {
        let done = scope.spawn(|| git_process::run(dir.path(), true, &commit, &stop));
        while !dir.path().join("begun").exists() && started.elapsed() < crate::LIMIT {
            thread::sleep(Duration::from_millis(20));
        }
        stop.stop();
        assert_eq!(done.join().expect("thread"), Err("Stopped".into()));
    });
    assert!(started.elapsed() < crate::LIMIT, "{:?}", started.elapsed());
}

/// 止めたら、フックが起こしたものも残さない。
#[test]
fn stopping_ends_everything_git_started() {
    let dir = repository();
    let marker = dir.path().join("late");
    hook(dir.path(), "pre-commit", "echo x > begun; sleep 3; echo x > late");
    fs::write(dir.path().join("a.txt"), "x").expect("write");
    let stop = Control::default();
    let commit = Operation::Commit { message: "x".into() };
    thread::scope(|scope| {
        let done = scope.spawn(|| git_process::run(dir.path(), true, &commit, &stop));
        let started = Instant::now();
        while !dir.path().join("begun").exists() && started.elapsed() < crate::LIMIT {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(dir.path().join("begun").exists(), "フックが始まらない");
        stop.stop();
        assert_eq!(done.join().expect("thread"), Err("Stopped".into()));
    });
    thread::sleep(Duration::from_secs(4));
    assert!(!marker.exists());
}

/// 信頼していない保管庫が外を指していれば、git を動かさない。
#[test]
fn an_untrusted_repository_does_not_reach_elsewhere() {
    let refused: Result<String, String> = Err(safety::ELSEWHERE.into());
    let write = |root: &Path, name: &str, content: &str| {
        let path = root.join(".git").join(name);
        fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        let old = fs::read_to_string(&path).unwrap_or_default();
        fs::write(path, old + content).expect("write");
    };
    let bad = [
        ("config", "[core]\n\tworktree = //host/share\n"),
        ("config", "[CORE] WorkTree=\"\\\\\\\\host\\\\share\"\n"),
        ("config", "[include]\n\tpath = other\n"),
        ("config", "[includeIf \"gitdir:**\"]\n\tpath = other\n"),
        ("config", "[core]\n\texcludesfile = //host/share\n"),
        ("config", "[core]\n\tattributesFile = //host/share\n"),
        ("config", "[mailmap]\n\tfile = //host/share\n"),
        ("config", "[diff]\n\torderFile = //host/share\n"),
        ("commondir", "//host/share\n"),
        ("objects/info/alternates", "//host/share\n"),
        ("objects/info/alternates", "\"\\057\\057host\"\n"),
    ];
    for (name, content) in bad {
        let dir = repository();
        run(dir.path(), false, Operation::Status).expect("status");
        write(dir.path(), name, content);
        assert_eq!(run(dir.path(), false, Operation::Status), refused, "{content}");
        assert_eq!(
            run(dir.path(), false, Operation::Log { count: 1, has_unsent: false }),
            refused,
            "{content}"
        );
    }
}

/// 中身を借りているだけの保管庫と、別に作った作業ツリーは見られる。
#[test]
fn nearby_repositories_are_read() {
    let (dir, place) = (repository(), tempfile::tempdir().expect("temp dir"));
    let (source, place) = (without_links(dir.path()), without_links(place.path()));
    let (shared, tree) = (place.join("shared"), place.join("tree"));
    git(&place, &["clone", "-q", "--shared", &source.to_string_lossy(), "shared"]);
    git(&source, &["worktree", "add", "-q", &tree.to_string_lossy()]);
    for root in [shared, tree] {
        run(&root, false, Operation::Status).expect("status");
        run(&root, false, Operation::Log { count: 1, has_unsent: false }).expect("log");
    }
}

/// 元の名前で別のファイルを作っていたら、上書きしない。
#[test]
fn taking_back_a_rename_keeps_a_new_file() {
    let dir = repository();
    git(dir.path(), &["mv", "a.txt", "b.txt"]);
    fs::write(dir.path().join("a.txt"), "mine").expect("write");
    let forget = Operation::Forget { path: "b.txt".into(), from: Some("a.txt".into()) };
    run(dir.path(), true, forget).expect_err("refused");
    assert_eq!(fs::read_to_string(dir.path().join("a.txt")).expect("read"), "mine");
    assert!(dir.path().join("b.txt").exists());
}

/// 設定を調べられなかったわけを隠さない。設定が壊れているのに、git が古いとだけ言わない。
#[test]
fn why_the_settings_cannot_be_read_is_told() {
    let dir = repository();
    let config = dir.path().join(".git").join("config");
    let broken = fs::read_to_string(&config).expect("read") + "[broken\n";
    fs::write(config, broken).expect("write");
    let said = git_process::run(dir.path(), false, &Operation::Status, &Control::default());
    assert!(said.as_ref().is_err_and(|reason| reason.contains("bad config")), "{said:?}");
}

/// 記録の候補に入れた変更も、もとに戻る。
#[test]
fn staged_changes_are_taken_back_too() {
    let dir = repository();
    let root = dir.path();
    fs::write(root.join("a.txt"), "staged\n").expect("write");
    git(root, &["add", "a.txt"]);
    fs::write(root.join("a.txt"), "later\n").expect("write");
    run(root, true, Operation::Restore { path: "a.txt".into() }).expect("restore");
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "one\ntwo\n");
    assert_eq!(changes(root), []);
}

/// 見るだけで保管庫を書き換えると、それを見張っている自分が、いつまでも見に行く。
#[test]
fn looking_writes_nothing() {
    let dir = repository();
    let root = dir.path();
    // 中身は同じで、時刻だけが違う。ふつうの `status` は、索引を書き直す
    fs::write(root.join("a.txt"), "one\ntwo\n").expect("write");
    let later = std::time::SystemTime::now() + Duration::from_secs(100);
    fs::File::options()
        .write(true)
        .open(root.join("a.txt"))
        .and_then(|f| f.set_modified(later))
        .expect("time");
    let index = || fs::read(root.join(".git").join("index")).expect("index");
    let before = index();
    fs::write(root.join("b.txt"), "new\n").expect("write");
    for is_trusted in [false, true] {
        for operation in [
            Operation::Status,
            Operation::Log { count: 9, has_unsent: false },
            Operation::Files { commit: "HEAD".into() },
            Operation::Show { revision: "HEAD".into(), path: "a.txt".into() },
            diff("a.txt", None, false),
            diff("a.txt", Some("HEAD"), false),
            diff("b.txt", None, true),
        ] {
            assert!(operation.is_read(), "{operation:?}");
            run(root, is_trusted, operation).expect("read");
        }
    }
    assert!(index() == before);
    git(root, &["status"]);
    assert!(index() != before, "確かめたことになっていない");
}

/// マージは、初めの親と比べる。取り込んだ側のファイルが出る。
#[test]
fn a_merge_lists_what_it_brought() {
    let dir = repository();
    let root = dir.path();
    git(root, &["checkout", "-q", "-b", "side"]);
    fs::write(root.join("b.txt"), "side\n").expect("write");
    run(root, true, Operation::Commit { message: "side".into() }).expect("commit");
    git(root, &["checkout", "-q", "main"]);
    fs::write(root.join("a.txt"), "main\n").expect("write");
    run(root, true, Operation::Commit { message: "main".into() }).expect("commit");
    git(root, &["merge", "-q", "--no-edit", "side"]);
    let files = run(root, false, Operation::Files { commit: "HEAD".into() }).expect("files");
    let files: Vec<_> = file_changes(&files).into_iter().map(|f| (f.path, f.change)).collect();
    assert_eq!(files, [("b.txt".to_owned(), Change::Added)]);
    let text = run(root, false, diff("b.txt", Some("HEAD"), false)).expect("diff");
    assert!(text.ends_with("@@ -0,0 +1 @@\n+side\n"), "{text}");
}

/// コミットに無いファイルを、ほかの失敗と見分ける。git の言い回しに頼るので、本物の git で確かめる。
#[test]
fn a_file_missing_from_a_commit_is_told_from_other_failures() {
    let dir = repository();
    let show = |dir: &Path, revision: &str, path: &str| {
        run(dir, true, Operation::Show { revision: revision.into(), path: path.into() })
    };
    assert!(show(dir.path(), "HEAD", "a.txt").is_ok());
    fs::write(dir.path().join("new.txt"), "x").expect("write");
    for path in ["none.txt", "new.txt", "日本語.txt"] {
        let reason = show(dir.path(), "HEAD", path).expect_err("missing");
        assert!(git::is_missing(&reason), "{reason}");
    }
    let empty = tempfile::tempdir().expect("dir");
    let other = show(empty.path(), "HEAD", "a.txt").expect_err("no repository");
    assert!(!git::is_missing(&other), "{other}");
    let other = show(dir.path(), "none", "a.txt").expect_err("no such commit");
    assert!(!git::is_missing(&other), "{other}");
    git(empty.path(), &["init", "-q"]);
    let unborn = show(empty.path(), "HEAD", "a.txt").expect_err("no commit");
    assert!(git::is_missing(&unborn), "{unborn}");
}

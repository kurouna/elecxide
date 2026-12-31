//! プラグインを、本物の仕組みで動かす。フォルダを読む所から、編集器の本文が変わる所まで。

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};

use constants::plugin::{MAX_FILE_BYTES, MAX_FILES, MAX_LEFT_BEHIND, POLL};
use editor::{Reply, Task};
use host::local;
use host::plugins::within::{Workshop, within};
use host::process::control::Control;
use host::worker::tasks;
use plugin::{Answer, Brake, Found, Input, Manifest, Order, Output, Program};
use tempfile::TempDir;

use crate::repository::link_folder;
use crate::session::{Running, start};

const ON: (&str, &str) = ("config.json", r#"{"enablePlugins": true, "pluginTimeout": 1}"#);

/// `run` の中身だけを書いたプラグイン。`output` は 1024 番地に置いてある。
fn wat(command: &str, output: &str, body: &str) -> String {
    let quoted = |s: &str| s.replace('\\', "\\5c").replace('"', "\\22");
    let describe = format!(r#"{{"commands":[{{"name":"{command}"}}]}}"#);
    let packed = |at: u64, len: usize| at << 32 | len as u64;
    let body = body.replace("ANSWER", &format!("(i64.const {})", packed(1024, output.len())));
    format!(
        r#"(module (memory (export "memory") 2)
          (data (i32.const 16) "{}") (data (i32.const 1024) "{}")
          (func (export "abi") (result i32) (i32.const 1))
          (func (export "alloc") (param i32) (result i32) (i32.const 8192))
          (func (export "describe") (result i64) (i64.const {}))
          (func (export "run") (param i32 i32) (result i64) {body}))"#,
        quoted(&describe),
        quoted(output),
        packed(16, describe.len()),
    )
}

/// 有効にして始め、読み終わるのを待つ。
fn with(plugins: &[(&str, &str)], text: &str) -> Running {
    let mut r = start(&[ON, ("a.txt", text)], &["a.txt"]);
    fs::create_dir(r.dir.path().join("plugins")).expect("folder");
    for (name, content) in plugins {
        fs::write(r.dir.path().join("plugins").join(name), content).expect("write");
    }
    r.until("ファイルを読む", |s| s.editor().buffer().name == "a.txt" && !s.editor().is_opening());
    r.run("reload-plugins");
    r.until("プラグインを読む", |s| s.editor().message().is_some_and(|m| m.contains("loaded")));
    r
}

impl Running {
    fn run(&mut self, command: &str) {
        self.session.handle_command(command, &mut self.host);
    }

    fn message(&self) -> String {
        self.session.editor().message().unwrap_or_default().to_owned()
    }

    /// 実行して、知らせが出るまで待つ。
    fn told(&mut self, command: &str) -> String {
        self.run(command);
        let head = format!("[{command}]");
        self.until(command, |s| s.editor().message().is_some_and(|m| m.starts_with(&head)));
        self.message()
    }
}

/// 裏の仕事を、その場で動かす。
fn ask(order: Order, control: &Control) -> Answer {
    let said = std::cell::RefCell::new(Vec::new());
    tasks::run(&Task::Plugin(order), None, control, |reply, _| said.borrow_mut().push(reply));
    match said.into_inner().pop() {
        Some(Reply::Plugin(answer)) => answer,
        other => panic!("{other:?}"),
    }
}

fn load(dir: &Path) -> Vec<Found> {
    match ask(Order::Load { dir: dir.to_owned() }, &Control::default()) {
        Answer::Loaded(found) => found.expect("folder"),
        other => panic!("{other:?}"),
    }
}

fn folder(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().expect("dir");
    for (name, content) in files {
        fs::write(dir.path().join(name), content).expect("write");
    }
    dir
}

fn input(text: &str) -> Box<Input> {
    Box::new(Input {
        command: "test".into(),
        text: text.into(),
        cursor: 0,
        selection: None,
        file_name: None,
        language: "Text".into(),
    })
}

#[test]
fn nothing_happens_while_plugins_are_off() {
    let mut r = start(&[("a.txt", "a")], &["a.txt"]);
    r.until("読む", |s| s.editor().buffer().name == "a.txt" && !s.editor().is_opening());
    r.keys("x");
    r.run("debug-plugins");
    assert!(r.text().contains("Plugins are disabled"));
    assert!(!r.dir.path().join("plugins").exists(), "フォルダも作らない");
}

/// 初めて有効にしたときの見本が、そのまま動く。
#[test]
fn the_sample_works_the_first_time() {
    let mut r = start(&[("a.txt", "a b")], &["a.txt"]);
    r.until("読む", |s| s.editor().buffer().name == "a.txt" && !s.editor().is_opening());
    r.run("enable-plugins");
    r.until("読み込み", |s| s.editor().message() == Some("1 plugin loaded"));
    assert_eq!(r.told("hello-world"), "[hello-world] Hello, World!");
    assert_eq!(r.text(), "Hello, World!a b");
    r.keys("C-/");
    assert_eq!(r.text(), "a b");
    let sample = r.dir.path().join("plugins/hello-world.wat");
    fs::remove_file(&sample).expect("remove");
    r.run("reload-plugins");
    r.until("読み直し", |s| s.editor().message() == Some("0 plugins loaded"));
    assert!(!sample.exists(), "消した見本は、作り直さない");
}

/// 大きな本文を渡しても、見本の `alloc` は足りるだけ広げる。
#[test]
fn the_sample_takes_a_large_text() {
    let sample = include_str!("../../../../examples/plugins/hello-world.wat");
    let mut r = with(&[("hello-world.wat", sample)], &"あいう\n".repeat(100_000));
    assert_eq!(r.told("hello-world"), "[hello-world] Hello, World!");
    assert!(r.text().starts_with("Hello, World!あいう\n"));
}

#[test]
fn a_plugin_starts_with_the_editor() {
    let good = wat("shout", r#"{"message":"hi"}"#, "ANSWER");
    let mut r = start(&[ON], &[]);
    fs::create_dir(r.dir.path().join("plugins")).expect("folder");
    fs::write(r.dir.path().join("plugins/a.wat"), good).expect("write");
    r.keys("x");
    r.until("読み込み", |s| s.editor().commands().get("shout").is_some());
    assert_eq!(r.message(), "", "うまくいったら黙っている");
    assert_eq!(r.told("shout"), "[shout] hi");
}

#[test]
fn bad_plugins_are_told_and_the_editor_goes_on() {
    let good = wat("good", r#"{"edits":[{"text":"ok "}],"message":"ok"}"#, "ANSWER");
    let mut r = with(
        &[
            ("broken.wat", "(module (oops))"),
            ("crash.wat", &wat("crash", "", "unreachable")),
            ("endless.wat", &wat("endless", "", "(loop (br 0)) (i64.const 0)")),
            ("garbage.wat", &wat("garbage", "not json", "ANSWER")),
            ("good.wat", &good),
            (
                "hungry.wat",
                &wat("hungry", "", "(loop (drop (memory.grow (i32.const 99))) (br 0)) (i64.const 0)"),
            ),
            ("misplaced.wat", &wat("misplaced", r#"{"edits":[{"start":9,"end":99,"text":""}]}"#, "ANSWER")),
            ("needs.wat", r#"(module (import "env" "open" (func)))"#),
            ("wild.wat", &wat("wild", "", "(i64.const -1)")),
        ],
        "text",
    );
    assert!(r.message().starts_with("7 plugins loaded — 2 issues: broken.wat:"), "{}", r.message());
    for (command, said) in [
        ("crash", "crashed"),
        ("endless", "It did not finish within 1 s"),
        ("garbage", "not valid JSON"),
        ("hungry", "memory"),
        ("misplaced", "outside the text"),
        ("wild", "It returned"),
    ] {
        let told = r.told(command);
        assert!(told.contains(said), "{command}: {told}");
        assert_eq!(r.text(), "text", "{command}");
    }
    r.told("good");
    assert_eq!(r.text(), "ok text");
    r.run("debug-plugins");
    r.until("一覧", |s| s.editor().buffer().text().to_string().contains("[loaded]"));
    let report = r.text();
    assert!(report.contains("[loaded] good.wat") && report.contains("[error] broken.wat"), "{report}");
    assert!(report.contains("env.open"), "{report}");
}

#[test]
fn c_g_stops_an_endless_plugin_and_a_macro_waiting_for_it() {
    // 2 度目は、受け取る本文が長いので終わらない
    let grown = "q".repeat(900);
    let output = format!(r#"{{"edits":[{{"text":"{grown}"}}]}}"#);
    let body = "(if (i32.gt_u (local.get 1) (i32.const 800)) (then (loop (br 0)))) ANSWER";
    let mut r = with(&[("a.wat", &wat("grow", &output, body))], "");
    r.keys("C-x ( M-x g r o w Enter");
    r.until("終わる", |s| s.editor().buffer().text().len() == 900);
    r.keys("- C-x )");
    r.run("grow");
    r.keys("C-g");
    assert_eq!(r.message(), "Canceled");
    r.keys("C-u 3 C-x e x");
    assert!(r.session.editor().is_waiting());
    r.keys("C-g");
    assert_eq!((r.message().as_str(), r.session.editor().is_waiting()), ("Quit", false));
    r.keys("y");
    assert_eq!(r.text(), grown + "-y", "マクロの残りも、待たせていた打鍵も捨てる");
}

/// マクロの中のプラグインを待つ間に打った文字は、終わってから入る。
#[test]
fn typing_waits_for_a_macro_with_a_plugin() {
    let quick = wat("quick", r#"{"edits":[{"text":"q"}]}"#, "ANSWER");
    let mut r = with(&[("b.wat", &quick)], "");
    r.keys("C-x ( M-x q u i c k Enter");
    r.until("終わる", |s| s.editor().buffer().text().len() == 1);
    r.keys("- C-x ) C-u 5 C-x e z");
    r.until("すべて終わる", |s| s.editor().buffer().text().to_string().ends_with('z'));
    assert_eq!(r.text(), "q-q-q-q-q-q-z");
}

#[test]
fn a_key_for_a_plugin_command_works() {
    let quick = wat("quick", r#"{"edits":[{"text":"q"}]}"#, "ANSWER");
    let mut r = start(&[ON, ("keybinds.json", r#"{"C-c q": "quick"}"#)], &[]);
    fs::create_dir(r.dir.path().join("plugins")).expect("folder");
    fs::write(r.dir.path().join("plugins/a.wat"), quick).expect("write");
    r.keys("x");
    r.until("読み込み", |s| s.editor().commands().get("quick").is_some());
    assert_eq!(r.message(), "", "足されたコマンドは、誤りに数えない");
    r.keys("C-c q");
    r.until("終わる", |s| s.editor().buffer().text().to_string() == "xq");
}

#[test]
fn only_plain_files_of_a_known_kind_are_read_in_order() {
    let good = wat("a", "{}", "ANSWER");
    let dir = folder(&[("b.wat", &good), ("a.WAT", &good), ("c.ts", "x"), ("wat", "x")]);
    fs::create_dir(dir.path().join("d.wat")).expect("folder");
    let files: Vec<_> = load(dir.path()).into_iter().map(|f| f.file).collect();
    assert_eq!(files, ["a.WAT", "b.wat"]);
}

#[test]
fn large_and_many_files_are_refused() {
    let dir = folder(&[]);
    let file = fs::File::create(dir.path().join("large.wasm")).expect("file");
    file.set_len(MAX_FILE_BYTES + 1).expect("length");
    let found = load(dir.path());
    assert!(found[0].plugin.as_ref().expect_err("large").contains("larger than"));
    for n in 0..=MAX_FILES {
        fs::write(dir.path().join(format!("{n:03}.wat")), "x").expect("write");
    }
    let found = load(dir.path());
    assert_eq!(found.len(), MAX_FILES + 1);
    let last = found.last().expect("last").plugin.as_ref().expect_err("too many");
    assert!(last.contains("Only the first"), "{last}");
}

/// 名乗るところで終わらないファイルが、ほかのファイルを巻き込まない。
#[test]
fn an_endless_description_is_stopped() {
    let good = wat("a", "{}", "ANSWER");
    let stuck = good.replace("(memory (export", "(start $s) (func $s (loop (br 0))) (memory (export");
    let dir = folder(&[("a.wat", &stuck), ("b.wat", &good)]);
    let found = load(dir.path());
    let said = found[0].plugin.as_ref().expect_err("endless");
    assert!(said.contains("did not finish"), "{said}");
    assert!(found[1].plugin.is_ok());
}

/// ネットワークの上のフォルダには、触るだけで認証情報が渡る。
#[test]
fn a_folder_on_a_network_is_not_touched() {
    let start = Instant::now();
    for order in [
        Order::Load { dir: "//server/share/plugins".into() },
        Order::Locate { dir: "//server/share/plugins".into() },
    ] {
        let said = match ask(order, &Control::default()) {
            Answer::Loaded(Err(said)) | Answer::Located(Err(said)) => said,
            other => panic!("{other:?}"),
        };
        assert!(said.contains("network"), "{said}");
    }
    assert!(start.elapsed() < Duration::from_secs(1));
}

/// 設定をまとめて別の所に置く人がいる。リンクの先がまたリンクでも、1 つずつ確かめてたどる。
#[test]
fn a_linked_folder_is_followed() {
    let real = folder(&[("a.wat", &wat("a", "{}", "ANSWER"))]);
    let home = tempfile::tempdir().expect("temp dir");
    let (link, again) = (home.path().join("plugins"), home.path().join("again"));
    link_folder(&link, real.path());
    link_folder(&again, &link);
    assert_eq!((load(&link).len(), load(&again).len()), (1, 1));
    // どこにも着かないものは使わない
    let (a, b) = (home.path().join("a"), home.path().join("b"));
    fs::create_dir(&b).expect("folder");
    link_folder(&a, &b);
    fs::remove_dir(&b).expect("remove");
    link_folder(&b, &a);
    for (order, answer) in
        [(Order::Load { dir: a.clone() }, "Loaded"), (Order::Locate { dir: a.clone() }, "Located")]
    {
        let said = format!("{:?}", ask(order, &Control::default()));
        assert!(said.starts_with(answer) && said.contains("not a folder on this PC"), "{said}");
    }
}

/// 設定のフォルダがリンクでも、初めの見本は、たどった先に作る。先がネットワークの上なら、作らない。
#[test]
fn the_folder_is_made_where_the_links_lead() {
    let (real, home) = (folder(&[]), folder(&[]));
    link_folder(&home.path().join("config"), real.path());
    let dir = home.path().join("config").join("plugins");
    let located = format!("{:?}", ask(Order::Locate { dir: dir.clone() }, &Control::default()));
    assert!(located.contains("enable-plugins") && !real.path().join("plugins").exists(), "{located}");
    assert_eq!(load(&dir).len(), 1);
    assert!(real.path().join("plugins/hello-world.wat").is_file());

    // 途中のリンクの先が無くなっていたら、作りもせず、まだ無いだけとも言わない
    let gone = folder(&[]);
    link_folder(&home.path().join("gone"), gone.path());
    drop(gone);
    let dir = home.path().join("gone").join("plugins");
    for order in [Order::Load { dir: dir.clone() }, Order::Locate { dir }] {
        let said = format!("{:?}", ask(order, &Control::default()));
        assert!(said.contains("not a folder on this PC"), "{said}");
    }

    let far = home.path().join("far");
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(r"\\elecxide-no-such-host\share", &far);
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink("//elecxide-no-such-host/share", &far);
    if !crate::can_link(&made) {
        return;
    }
    let dir = far.join("plugins");
    for order in [Order::Load { dir: dir.clone() }, Order::Locate { dir }] {
        let said = format!("{:?}", ask(order, &Control::default()));
        assert!(said.contains("not a folder on this PC"), "{said}");
    }
}

#[test]
fn locating_points_into_the_folder() {
    let dir = folder(&[]);
    let locate = |dir: &Path| match ask(Order::Locate { dir: dir.to_owned() }, &Control::default()) {
        Answer::Located(found) => found,
        other => panic!("{other:?}"),
    };
    let real = local::followed(dir.path()).expect("folder");
    assert_eq!(locate(dir.path()).as_deref(), Ok(&*real));
    fs::write(dir.path().join("a.wat"), "x").expect("write");
    assert_eq!(locate(dir.path()), Ok(real.join("a.wat")));
    let said = locate(&dir.path().join("none")).expect_err("missing");
    assert!(said.contains("enable-plugins"), "{said}");
}

/// 動いている間に止めると、時間切れを待たずに終わる。
#[test]
fn stopping_does_not_wait_for_the_limit() {
    let dir = folder(&[("a.wat", &wat("a", "", "(loop (br 0)) (i64.const 0)"))]);
    let (_, program) = load(dir.path()).remove(0).plugin.expect("loaded");
    let control = Control::default();
    let order = Order::Run { program, input: input(""), limit: crate::LIMIT };
    let start = Instant::now();
    let answer = std::thread::scope(|scope| {
        let running = scope.spawn(|| ask(order, &control));
        std::thread::sleep(POLL * 5);
        control.stop();
        running.join().expect("no panic")
    });
    assert!(matches!(&answer, Answer::Ran(Err(said)) if said == "Canceled"), "{answer:?}");
    assert!(start.elapsed() < crate::LIMIT);
}

/// 決めた時間を過ぎてからできたものは、使わない。やめたときは、時間のせいにしない。
#[test]
fn what_comes_too_late_is_not_used() {
    let after_the_pull = |brake: &Brake| {
        while !brake.is_pulled() {
            std::thread::sleep(POLL);
        }
        Ok(1)
    };
    let said = within(POLL, &Control::default(), after_the_pull).expect_err("late");
    assert!(said.contains("did not finish"), "{said}");
    let control = Control::default();
    let stopped = within(crate::LIMIT, &control, |brake| {
        control.stop();
        after_the_pull(brake)
    });
    assert_eq!(stopped, Err("Canceled".into()));
}

/// 置いていったものが多ければ、もう始めない。終わらないファイルを並べても、スレッドは増え続けない。
#[test]
fn only_so_many_are_left_behind() {
    static SHOP: Workshop = Workshop::new();
    let (release, wait) = std::sync::mpsc::channel::<()>();
    let wait = Arc::new(std::sync::Mutex::new(wait));
    for key in 0..MAX_LEFT_BEHIND as u64 {
        let wait = wait.clone();
        let stuck = move || {
            _ = wait.lock().map(|wait| wait.recv());
            Ok(())
        };
        assert!(SHOP.or_leave(POLL, &Control::default(), key, stuck).is_err());
    }
    let start = Instant::now();
    let said = SHOP.or_leave(crate::LIMIT, &Control::default(), 99, || Ok(())).expect_err("too many");
    assert!(said.contains("still being compiled") && start.elapsed() < crate::LIMIT, "{said}");
    drop(release);
    while SHOP.or_leave(crate::LIMIT, &Control::default(), 99, || Ok(())).is_err() {
        assert!(start.elapsed() < crate::LIMIT, "終わっても、場所が空かない");
        std::thread::sleep(POLL);
    }
}

/// 前のものが終わるのを待った時間は、自分の仕事の時間に数えない。読み直すたびに、時間切れになってしまう。
#[test]
fn waiting_for_a_turn_is_not_working() {
    static SHOP: Workshop = Workshop::new();
    // 混んでいても、差の分は間に合う
    let (limit, long) = (Duration::from_millis(4000), Duration::from_millis(2500));
    let work = move || {
        std::thread::sleep(long);
        Ok(1)
    };
    // 読んでいる途中でやめて、すぐ読み直す
    let control = Control::default();
    std::thread::scope(|scope| {
        let first = scope.spawn(|| SHOP.or_leave(limit, &control, 1, work));
        std::thread::sleep(POLL * 2);
        control.stop();
        assert_eq!(first.join().expect("no panic"), Err("Canceled".into()));
    });
    assert_eq!(SHOP.or_leave(limit, &Control::default(), 1, work), Ok(1));
}

/// 時間を過ぎてまだ動いているものと同じものは、待っても過ぎるので、すぐ断る。後ろのプラグインを待たせない。
#[test]
fn what_was_too_late_is_refused_at_once() {
    static SHOP: Workshop = Workshop::new();
    let (release, wait) = std::sync::mpsc::channel::<()>();
    let late = SHOP.or_leave(POLL, &Control::default(), 1, move || {
        _ = wait.recv();
        Ok(())
    });
    assert!(late.is_err());
    let start = Instant::now();
    assert!(SHOP.or_leave(crate::LIMIT, &Control::default(), 1, || Ok(())).is_err());
    assert!(start.elapsed() < crate::LIMIT / 2, "{:?}", start.elapsed());
    drop(release);
}

/// 置いていくと決まる前でも、同時に動くものの数は上限を超えない。
#[test]
fn no_more_than_the_limit_run_at_once() {
    static SHOP: Workshop = Workshop::new();
    let (now, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let (now, most) = (&*Box::leak(Box::new(now)), &*Box::leak(Box::new(most)));
    let done = std::thread::scope(|scope| {
        let start = |key| {
            scope.spawn(move || {
                let work = move || {
                    most.fetch_max(now.fetch_add(1, SeqCst) + 1, SeqCst);
                    std::thread::sleep(POLL);
                    now.fetch_sub(1, SeqCst);
                    Ok(())
                };
                SHOP.or_leave(crate::LIMIT, &Control::default(), key, work).is_ok()
            })
        };
        let all: Vec<_> = (0..MAX_LEFT_BEHIND as u64 * 4).map(start).collect();
        all.into_iter().map(|running| running.join()).collect::<Vec<_>>()
    });
    assert!(done.iter().all(|ok| matches!(ok, Ok(true))), "順番を待てば、すべて終わる");
    assert!(most.load(SeqCst) <= MAX_LEFT_BEHIND, "{most:?}");
}

/// 誤りの文には、プラグインの書いた文字が混じる。並びを変える文字や、限りの無い長さのまま見せない。
#[test]
fn what_went_wrong_is_readable() {
    let odd = format!("(module\n  (\u{202e}\u{1b}[31m{}))", "x".repeat(5000));
    let dir = folder(&[("a.wat", &odd)]);
    let said = load(dir.path()).remove(0).plugin.expect_err("broken");
    assert!(said.contains('\n') && said.contains(":2:"), "行に分かれたまま: {said}");
    assert!(!said.contains(['\u{202e}', '\u{1b}']) && said.len() < 5000, "{} {said:?}", said.len());
}

/// 動かす仕組みが、プラグインの書いた文字を入れた誤りを返す。
#[derive(Debug)]
struct Complaining;

impl Program for Complaining {
    fn describe(&self, _: &Brake) -> Result<Manifest, String> {
        unreachable!("もう名乗っている")
    }

    fn run(&self, _: &Input, _: &Brake) -> Result<Output, String> {
        Err("bad \u{202e}\u{1b}name".into())
    }
}

/// 動かしたときの誤りも、見せられるものにして返る。
#[test]
fn a_failed_run_is_readable() {
    let order = Order::Run { program: Arc::new(Complaining), input: input(""), limit: crate::LIMIT };
    let Answer::Ran(Err(said)) = ask(order, &Control::default()) else { panic!("no error") };
    assert_eq!(said, "bad   name");
}

/// フォルダの中のリンクは、ファイルを指していても読まない。
#[test]
fn a_linked_file_is_not_read() {
    let (real, dir) = (folder(&[("a.wat", &wat("a", "{}", "ANSWER"))]), folder(&[]));
    if crate::link_file(&dir.path().join("b.wat"), &real.path().join("a.wat")) {
        assert_eq!(load(dir.path()).len(), 0);
    }
}

/// 機械語に直すのは途中で止められない。終わらないものは置いて、先へ進む。
#[test]
fn what_cannot_be_stopped_is_left_behind() {
    static SHOP: Workshop = Workshop::new();
    let started = Arc::<AtomicUsize>::default();
    let (release, wait) = std::sync::mpsc::channel::<()>();
    let count = started.clone();
    let stuck = move || {
        count.fetch_add(1, SeqCst);
        _ = wait.recv();
        Ok(0)
    };
    let said = SHOP.or_leave(POLL, &Control::default(), 1, stuck).expect_err("too long");
    assert!(said.contains("to compile"), "{said}");
    assert_eq!(SHOP.or_leave(crate::LIMIT, &Control::default(), 2, || Ok(1)), Ok(1));
    // 読み直しても、同じものがもう 1 つ動き出すことは無い
    let count = started.clone();
    let again = move || Ok(count.fetch_add(1, SeqCst));
    assert_eq!(SHOP.or_leave(POLL, &Control::default(), 1, again.clone()), Err(said));
    assert!(started.load(SeqCst) <= 1);
    drop(release);
    let start = Instant::now();
    while SHOP.or_leave(crate::LIMIT, &Control::default(), 1, again.clone()).is_err() {
        assert!(start.elapsed() < crate::LIMIT, "終われば、また始められる");
        std::thread::sleep(POLL);
    }
    assert_eq!(started.load(SeqCst), 2);

    let broken: Result<(), _> = SHOP.or_leave(crate::LIMIT, &Control::default(), 3, || panic!("on purpose"));
    assert!(broken.is_err(), "落ちても、編集器は続く");
    assert_eq!(
        SHOP.or_leave(crate::LIMIT, &Control::default(), 3, || Ok(1)),
        Ok(1),
        "落ちたものは、場所を空ける"
    );
    assert_eq!(SHOP.or_leave(crate::LIMIT, &crate::stopped(), 4, || Ok(1)), Err("Canceled".into()));
}

/// やめるよう言われて置いていったものも、決めた時間を過ぎれば、終わらないものとして断る。
#[test]
fn what_was_canceled_and_never_ends_is_refused_at_once() {
    static SHOP: Workshop = Workshop::new();
    const SHORT: Duration = Duration::from_secs(1);
    let (release, wait) = std::sync::mpsc::channel::<()>();
    let control = Arc::new(Control::default());
    let begun = control.clone();
    let start = Instant::now();
    let left = SHOP.or_leave(SHORT, &control, 1, move || {
        begun.stop();
        _ = wait.recv();
        Ok(())
    });
    assert_eq!(left, Err("Canceled".into()));
    std::thread::sleep(SHORT.saturating_sub(start.elapsed()) + POLL);
    let start = Instant::now();
    assert!(SHOP.or_leave(crate::LIMIT, &Control::default(), 1, || Ok(())).is_err());
    assert!(start.elapsed() < crate::LIMIT / 2, "{:?}", start.elapsed());
    drop(release);
}

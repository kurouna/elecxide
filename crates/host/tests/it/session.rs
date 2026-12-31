//! 編集器・裏の仕事・設定をつないだ動き。一時フォルダの実ファイルを使う。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use editor::{Action, Bottom, Chord, Handled, HostEvent, Input};
use host::input_method::{Engine, Reply, StartEngine};
use host::placement::Placement;
use host::{ChooseEngine, Paths, Request, Session};
use serde_json::Value;
use style::Face;
use tempfile::TempDir;
use testkit::{FakeHost, SIZES};

/// 案内が出ると空の `*scratch*` から始まらないので、書いていなければ止めておく。
fn start_empty(config: &Path) {
    // 読めない設定を試すものは、そのままにする
    let written = if config.exists() { fs::read_to_string(config) } else { Ok("{}".into()) };
    let Some(Value::Object(mut settings)) = written.ok().and_then(|json| serde_json::from_str(&json).ok())
    else {
        return;
    };
    settings.entry("showStartupScreen").or_insert(false.into());
    fs::write(config, Value::Object(settings).to_string()).expect("config");
}

pub struct Running {
    pub session: Session,
    pub host: FakeHost,
    woken: Receiver<()>,
    pub dir: TempDir,
}

pub fn start(files: &[(&str, &str)], open: &[&str]) -> Running {
    start_with(files, open, Box::new(host::engine_of))
}

pub(crate) fn start_with(files: &[(&str, &str)], open: &[&str], engine: ChooseEngine) -> Running {
    let dir = tempfile::tempdir().expect("dir");
    for (name, content) in files {
        fs::write(dir.path().join(name), content).expect("write");
    }
    start_in(dir, open, engine)
}

/// 用意の済んだフォルダで始める。
pub(crate) fn start_in(dir: TempDir, open: &[&str], engine: ChooseEngine) -> Running {
    let root = dir.path().to_owned();
    start_empty(&root.join("config.json"));
    let paths = Paths { config: root.clone(), home: root.clone(), current: root, program: None, mozc: None };
    let (sender, woken) = channel();
    let wake = Arc::new(move || _ = sender.send(()));
    let session = Session::with_engine(&paths, open.iter().map(PathBuf::from).collect(), wake, engine);
    Running { session, host: FakeHost::default(), woken, dir }
}

impl Running {
    /// 裏の仕事を待ちながら、条件が成り立つまで進める。
    pub fn until(&mut self, what: &str, done: impl Fn(&Session) -> bool) {
        self.session.poll(&mut self.host);
        while !done(&self.session) {
            self.woken.recv_timeout(crate::LIMIT).unwrap_or_else(|_| panic!("{what} が起きない"));
            self.session.poll(&mut self.host);
        }
    }

    /// 終える。混んでいて 1 度では待ち切れなくても、終わるまで待つ。
    pub fn end(&mut self) {
        let limit = Instant::now() + crate::LIMIT;
        while !self.session.shut_down() {
            assert!(Instant::now() < limit, "終わらない");
        }
    }

    /// 使う人と同じに、名前を打って実行する。
    pub fn run(&mut self, command: &str) {
        self.keys("M-x");
        for c in command.chars() {
            let _ = self.session.handle(Input::Text(c.into()), &mut self.host);
        }
        self.keys("Enter");
    }

    pub fn keys(&mut self, keys: &str) {
        for chord in Chord::parse_sequence(keys).expect("keys") {
            if self.session.handle(Input::Key(chord), &mut self.host) == Handled::No
                && let Some(c) = chord.printable()
            {
                let _ = self.session.handle(Input::Text(c.into()), &mut self.host);
            }
        }
    }

    pub fn text(&self) -> String {
        self.session.editor().buffer().text().to_string()
    }
}

#[test]
fn opening_editing_saving_and_quitting() {
    let mut r = start(&[("a.txt", "one\r\n")], &["a.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    r.keys("X C-x C-c y");
    let mut requests = Vec::new();
    while !requests.contains(&Request::Quit) {
        r.woken.recv_timeout(crate::LIMIT).expect("保存の返事");
        r.session.poll(&mut r.host);
        requests.extend(r.session.take_requests());
    }
    assert_eq!(fs::read_to_string(r.dir.path().join("a.txt")).expect("read"), "Xone\r\n");
}

#[test]
fn several_files_are_opened_in_order() {
    let mut r = start(&[("a.txt", "a"), ("b.txt", "b")], &["a.txt", "b.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "b.txt");
    assert_eq!(r.text(), "b");
}

#[test]
fn colours_arrive_and_follow_typing() {
    let mut r = start(&[("a.rs", "fn a() {}\n")], &["a.rs"]);
    let keyword = |s: &Session| {
        let frame = s.frame(&editor::Cells { tab_width: 4 });
        frame.windows[0].rows[0].spans.iter().find(|(_, f)| *f == Face::Keyword).map(|(r, _)| r.clone())
    };
    r.until("色分け", |s| keyword(s) == Some(0..2));
    r.keys("Space Space");
    assert_eq!(keyword(&r.session), Some(2..4), "届くまでは前の色をずらす");
    r.keys("C-e Enter");
    for c in "let x".chars() {
        let _ = r.session.handle(Input::Text(c.into()), &mut r.host);
    }
    r.until("2 行目の色", |s| {
        let frame = s.frame(&editor::Cells { tab_width: 4 });
        frame.windows[0].rows[1].spans.iter().any(|(r, f)| *f == Face::Keyword && *r == (0..3))
    });
}

/// Markdown の見出しは行から、色は木から求める。どちらも届き、見出しを頼んだ後の編集にも色が付いてくる。
#[test]
fn a_document_has_both_colours_and_headings() {
    let mut r = start(&[("a.md", "# 題\n\n*a* b\n")], &["a.md"]);
    let faces = |s: &Session, row: usize, wanted: Face| {
        let frame = s.frame(&editor::Cells { tab_width: 4 });
        let main = frame.windows.iter().find(|w| w.rows.iter().any(|row| row.text.contains("*a*")));
        let spans = main.and_then(|w| w.rows.get(row)).map(|row| row.spans.iter());
        spans.into_iter().flatten().filter(|(_, face)| *face == wanted).count()
    };
    r.until("文の中の色", |s| faces(s, 0, Face::Heading) == 1 && faces(s, 2, Face::Emphasis) == 1);
    r.keys("C-c o");
    r.until("見出し", |s| {
        let frame = s.frame(&editor::Cells { tab_width: 4 });
        frame
            .windows
            .iter()
            .any(|w| w.mode_line.name != "a.md" && w.rows.iter().any(|row| row.text.contains("題")))
    });
    r.keys("C-x o M-> *");
    for c in "c*".chars() {
        let _ = r.session.handle(Input::Text(c.into()), &mut r.host);
    }
    r.until("足した行の色", |s| faces(s, 3, Face::Emphasis) == 1);
}

#[test]
fn labels_come_up_after_a_pause() {
    let mut r = start(&[("a.txt", "ab\ncb\n")], &["a.txt"]);
    r.until("opened", |s| s.editor().buffer().text().len() == 6);
    r.keys("C-' b");
    r.until("labels", |s| !s.editor().accepts_text());
    r.keys("b");
    assert_eq!(r.session.editor().view().cursor(), 4);
}

#[test]
fn a_changed_setting_is_written_back() {
    let mut r = start(&[("config.json", r#"{"mine": 1, "tabWidth": 2, "showParenMode": true}"#)], &[]);
    assert_eq!(r.session.editor().settings().tab_width, 2);
    r.run("line-number-mode");
    let path = r.dir.path().join("config.json");
    let expected = "{\n  \"mine\": 1,\n  \"tabWidth\": 2,\n  \"showParenMode\": true,\n  \"showStartupScreen\": false,\n  \"lineNumberMode\": true\n}\n";
    let deadline = Instant::now() + crate::LIMIT;
    while fs::read_to_string(&path).expect("read") != expected {
        assert!(Instant::now() < deadline, "{:?}", fs::read_to_string(&path));
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn the_users_keys_are_used() {
    let mut r = start(&[("keybinds.json", r#"{"C-t": "mark-whole-buffer", "C-q": "nope"}"#)], &[]);
    r.until("知らせ", |s| s.editor().message().is_some_and(|m| m.contains("unknown command(s): nope")));
    r.keys("a b C-t C-w");
    assert_eq!(r.text(), "");
}

#[test]
fn without_an_engine_the_system_input_method_is_toggled() {
    let mut r = start(&[], &[]);
    r.keys("C-\\");
    assert_eq!(r.session.take_requests(), [Request::ToggleOsInputMethod]);
    assert!(r.session.accepts_os_input_method());
    r.keys("C-x");
    assert!(!r.session.accepts_os_input_method());
}

#[test]
fn a_missing_helper_falls_back() {
    let config = r#"{"japaneseInputMethod": "mozc", "mozcHelperPath": "no-such-helper.exe"}"#;
    let mut r = start(&[("config.json", config)], &[]);
    let failed =
        |s: &Session| s.editor().message().is_some_and(|m| m.contains("using the system input method"));
    r.until("起動の失敗", failed);
    r.keys("C-\\ a");
    assert_eq!(r.session.take_requests(), [Request::ToggleOsInputMethod]);
    assert_eq!(r.text(), "a");
}

/// 打った文字を大文字にして確定するだけのエンジン。
struct Shout;

impl Engine for Shout {
    fn name(&self) -> &'static str {
        "Shout"
    }

    fn send(&mut self, key: &str) -> io::Result<Reply> {
        let c = key.parse().ok().and_then(char::from_u32);
        let committed = c.map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        Ok(Reply { consumed: true, committed, ..Reply::default() })
    }
}

/// 送ると、エンジンの起動が終わる。
fn with_slow_engine() -> (Running, Sender<()>) {
    let (engine, go) = slow_engine();
    (start_with(&[], &[], engine), go)
}

fn slow_engine() -> (ChooseEngine, Sender<()>) {
    let (go, gate) = channel::<()>();
    let start: StartEngine = Box::new(move |_| {
        gate.recv().map_err(io::Error::other)?;
        Ok(Box::new(Shout))
    });
    let mut start = Some(start);
    (Box::new(move |_, _| Ok(start.take())), go)
}

/// 応えないエンジンを待ったままだと、設定を直しても、終えようとしても、何秒も待たせる。
#[test]
fn an_engine_that_never_starts_is_given_up_when_another_is_chosen() {
    let (told, stopped) = channel();
    let mut starts = 0;
    let choose: ChooseEngine = Box::new(move |_, _| {
        starts += 1;
        let (told, is_first) = (told.clone(), starts == 1);
        Ok(Some(Box::new(move |is_stopped| {
            while is_first && !is_stopped() {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            told.send(is_first).map_err(io::Error::other)?;
            Ok(Box::new(Shout) as Box<dyn Engine + Send>)
        })))
    });
    let mut r = start_with(&[], &[], choose);
    r.run("mozc-restart");
    assert_eq!(stopped.recv_timeout(crate::LIMIT), Ok(true), "やめない");
    r.until("起動し直し", |s| s.editor().message() == Some("Input method restarted"));
}

#[test]
fn keys_wait_for_a_slow_engine() {
    let (mut r, go) = with_slow_engine();
    r.keys("x C-\\ a b C-a c");
    assert_eq!(r.text(), "x", "エンジンが来るまで待たせる");
    go.send(()).expect("go");
    r.until("起動", |s| s.is_composer_on());
    assert_eq!(r.text(), "CxAB");
}

/// 自前のエンジンを選んだら、入れていない間も、起動を待つ間も、OS の IME は使わない。両方が動くと、切ったつもりで日本語になる。
#[test]
fn the_system_input_method_stays_out_of_the_way_of_an_engine() {
    let (mut r, go) = with_slow_engine();
    assert!(r.session.editor().accepts_text() && !r.session.accepts_os_input_method(), "起動中");
    go.send(()).expect("go");
    r.keys("ZenkakuHankaku");
    r.until("起動", Session::is_composer_on);
    assert!(!r.session.accepts_os_input_method(), "入れている間");
    r.keys("a ZenkakuHankaku b");
    assert!(!r.session.is_composer_on() && !r.session.accepts_os_input_method(), "切っている間");
    assert_eq!((r.text(), r.session.take_requests()), ("Ab".into(), vec![]));
}

/// ファイルの名前を打つ途中でも入れられ、変換した文字はミニバッファに入る。コマンドの名前は、入れたままでも変換しない。
#[test]
fn a_file_name_is_typed_with_the_engine() {
    let (mut r, go) = with_slow_engine();
    go.send(()).expect("go");
    r.keys("C-x C-f a C-\\");
    r.until("起動", |s| s.is_composer_on());
    r.keys("b C-\\ c C-\\ d");
    let typed = r.session.editor().prompt().expect("a prompt").1;
    assert!(typed.ends_with("aBcD"), "{typed}");
    r.keys("C-g M-x k i l");
    assert_eq!(r.session.editor().prompt().map(|p| p.1).as_deref(), Some("kil"));
}

#[test]
fn waiting_for_the_engine_can_be_given_up() {
    let (mut r, go) = with_slow_engine();
    r.keys("C-\\ a C-g b");
    assert_eq!(r.text(), "b");
    r.keys("C-\\ c");
    drop(go);
    r.until("起動の失敗", |s| s.editor().buffer().text().len() == 2);
    assert_eq!(r.text(), "bc", "起動に失敗しても、打った分は残る");
    assert_eq!(r.session.take_requests(), [Request::ToggleOsInputMethod]);
}

/// 消えるときに知らせるエンジン。
struct Farewell(Sender<&'static str>);

impl Engine for Farewell {
    fn name(&self) -> &'static str {
        "Farewell"
    }

    fn send(&mut self, _: &str) -> io::Result<Reply> {
        Ok(Reply::default())
    }
}

impl Drop for Farewell {
    fn drop(&mut self) {
        let _ = self.0.send("消えた");
    }
}

#[test]
fn the_engine_follows_the_settings() {
    let (sender, log) = channel();
    let choose: ChooseEngine = Box::new(move |settings, _| {
        let sender = sender.clone();
        let start: StartEngine = Box::new(move |_| {
            let _ = sender.send("始まった");
            Ok(Box::new(Farewell(sender)))
        });
        Ok((settings.input_method == settings::InputMethod::Mozc).then_some(start))
    });
    let next = || log.recv_timeout(crate::LIMIT).expect("エンジンの出入り");
    let mut r = start_with(&[], &[], choose);
    r.keys("C-\\");
    assert_eq!(r.session.take_requests(), [Request::ToggleOsInputMethod], "初めは OS の IME");

    r.keys("M-x s e t - j a p a n e s e - i n p u t - m e t h o d Enter m o z c");
    assert!(log.try_recv().is_err(), "選んでいる間は始めない");
    r.keys("Enter");
    assert_eq!(next(), "始まった");
    r.keys("C-\\");
    r.until("起動", |s| s.is_composer_on());

    r.run("line-number-mode");
    assert!(r.session.is_composer_on(), "ほかの設定では入れ替えない");
    r.keys("M-x s e t - m o z c - p r o f i l e - d i r Enter");
    assert!(log.try_recv().is_err());
    for c in "/tmp/p".chars() {
        let _ = r.session.handle(Input::Text(c.into()), &mut r.host);
    }
    r.keys("Enter");
    assert_eq!((next(), next()), ("消えた", "始まった"), "前のものが終わってから始める");
}

/// 打鍵に応えないエンジン。`gate` が開くまで、消え終わらない。
struct Stuck {
    log: Sender<(&'static str, std::thread::ThreadId)>,
    gate: Arc<std::sync::Mutex<Receiver<()>>>,
    /// 画面のスレッド。
    screen: std::thread::ThreadId,
}

impl Engine for Stuck {
    fn name(&self) -> &'static str {
        "Stuck"
    }

    fn send(&mut self, _: &str) -> io::Result<Reply> {
        Err(io::ErrorKind::TimedOut.into())
    }
}

impl Drop for Stuck {
    fn drop(&mut self) {
        let me = std::thread::current().id();
        let _ = self.log.send(("消え始めた", me));
        // 画面のスレッドで消していたら、待たずに試験を落とす
        if me != self.screen {
            let _ = self.gate.lock().map(|gate| gate.recv_timeout(crate::LIMIT));
        }
        let _ = self.log.send(("消えた", me));
    }
}

/// 応えなくなったエンジンは裏で片付け、画面を待たせない。起動し直したものは、前のものが消えてから始まる。
#[test]
fn a_stuck_engine_is_put_away_in_the_background_and_restarted() {
    let (sender, log) = channel();
    let (open, gate) = channel();
    let gate = Arc::new(std::sync::Mutex::new(gate));
    let screen = std::thread::current().id();
    let mut starts = 0;
    let choose: ChooseEngine = Box::new(move |_, _| {
        starts += 1;
        let (log, gate, is_first) = (sender.clone(), gate.clone(), starts == 1);
        Ok(Some(Box::new(move |_| {
            let _ = log.send(("始まった", std::thread::current().id()));
            Ok(if is_first {
                Box::new(Stuck { log, gate, screen }) as Box<dyn Engine + Send>
            } else {
                Box::new(Shout)
            })
        })))
    });
    let next = || log.recv_timeout(crate::LIMIT).expect("エンジンの出入り");
    let mut r = start_with(&[], &[], choose);
    r.keys("C-\\");
    r.until("起動", Session::is_composer_on);
    assert_eq!(next().0, "始まった");
    r.keys("a");
    assert!(r.session.editor().message().is_some_and(|m| m.contains("mozc-restart")));
    let (what, thread) = next();
    assert_eq!(what, "消え始めた");
    assert_ne!(thread, std::thread::current().id(), "画面のスレッドで待たない");
    assert_eq!(r.text(), "a", "打った文字は残る");

    r.run("mozc-restart");
    r.keys("b");
    assert_eq!(r.text(), "ab");
    std::thread::sleep(Duration::from_millis(20));
    assert!(log.try_recv().is_err(), "前のものが消えるまで始めない");
    open.send(()).expect("open");
    assert_eq!([next().0, next().0], ["消えた", "始まった"]);
    r.until("起動し直し", |s| s.editor().message() == Some("Input method restarted"));
    r.keys("C-\\ c");
    assert_eq!(r.text(), "abC");

    // 入れたまま起動し直せば、続きもそのまま打てる
    r.run("mozc-restart");
    r.keys("d");
    r.until("起動し直し", Session::is_composer_on);
    assert_eq!(r.text(), "abCD");
}

#[test]
fn restarting_what_is_not_used_says_so() {
    let mut r = start(&[], &[]);
    r.run("mozc-restart");
    let said = "Ready to look up kanji again; typing uses the system input method";
    assert_eq!(r.session.editor().message(), Some(said));
    assert!(r.session.take_requests().is_empty());
}

#[test]
fn mozc_without_its_helper_is_explained_when_it_is_chosen() {
    let mut r = start(&[], &[]);
    r.keys("M-x s e t - j a p a n e s e - i n p u t - m e t h o d Enter m o z c Enter");
    r.until("知らせ", |s| s.editor().message().is_some_and(|m| m.contains("mozc-helper-path")));
    // 起動のたびには言わない
    let mut r = start(&[("a.txt", "x"), ("config.json", r#"{"japaneseInputMethod": "mozc"}"#)], &["a.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    assert!(
        !r.session.editor().message().is_some_and(|m| m.contains("mozc")),
        "{:?}",
        r.session.editor().message()
    );
    r.keys("C-\\");
    assert_eq!(r.session.take_requests(), [Request::ToggleOsInputMethod]);
}

/// 何も設定しなくても、同梱の Mozc で、ローマ字から漢字を探せる。
#[test]
fn kanji_is_found_with_the_bundled_helper_alone() {
    let Some(mozc) = crate::mozc_helper() else { return };
    let dir = tempfile::tempdir().expect("dir");
    fs::write(dir.path().join("a.txt"), "x 記者").expect("write");
    let root = dir.path().to_owned();
    let paths =
        Paths { config: root.clone(), home: root.clone(), current: root, program: None, mozc: Some(mozc) };
    let (sender, woken) = channel();
    let wake = Arc::new(move || _ = sender.send(()));
    let session = Session::with_engine(&paths, vec!["a.txt".into()], wake, Box::new(host::engine_of));
    let mut r = Running { session, host: FakeHost::default(), woken, dir };
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt" && !s.editor().is_opening());
    r.keys("C-s k i s h a");
    r.until("候補", |s| s.editor().view().cursor() == "x 記者".len());
    r.end();
}

/// 変換エンジンを使っている間も、終了の確認に答えられ、すぐに終われる。
#[test]
fn quitting_with_the_real_helper_is_quick() {
    let Some(helper) = crate::mozc_helper() else { return };
    let config = serde_json::json!({ "japaneseInputMethod": "mozc", "mozcHelperPath": helper.to_str() });
    let mut r = start(&[("a.txt", ""), ("config.json", &config.to_string())], &["a.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    r.keys("C-\\ n i h o n g o Space Enter");
    r.until("変換", |s| s.is_composer_on());
    assert!(!r.text().is_empty(), "{:?}", r.session.editor().message());
    r.keys("C-x C-c n");
    assert_eq!(r.session.take_requests(), [Request::Quit]);
    let start = Instant::now();
    assert!(r.session.shut_down());
    assert!(start.elapsed() < constants::input_method::EXIT_TIMEOUT, "{:?}", start.elapsed());
}

/// 学習を書き終えないエンジンがあれば、上限で諦めて、終わっていないと言う。もう 1 度呼べば、続きを待つ。
#[test]
fn an_engine_that_does_not_leave_is_waited_for_again() {
    let (sender, log) = channel();
    let (open, gate) = channel();
    let gate = Arc::new(std::sync::Mutex::new(gate));
    let screen = std::thread::current().id();
    let choose: ChooseEngine = Box::new(move |_, _| {
        let (log, gate) = (sender.clone(), gate.clone());
        Ok(Some(Box::new(move |_| Ok(Box::new(Stuck { log, gate, screen }) as Box<dyn Engine + Send>))))
    });
    let mut r = start_with(&[], &[], choose);
    r.keys("C-\\");
    r.until("起動", Session::is_composer_on);
    assert!(!r.session.shut_down(), "まだ消えていない");
    open.send(()).expect("open");
    r.end();
    let said: Vec<_> = log.try_iter().map(|(what, _)| what).collect();
    assert_eq!(said, ["消え始めた", "消えた"]);
}

/// 書き込みも同じ。
#[test]
fn writing_that_does_not_end_is_waited_for_again() {
    let dir = tempfile::tempdir().expect("dir");
    fs::write(dir.path().join("a.txt"), "x").expect("write");
    let root = dir.path().to_owned();
    let paths = Paths { config: root.clone(), home: root.clone(), current: root, program: None, mozc: None };
    let (sender, woken) = channel();
    let (gate, screen) = (Arc::new(std::sync::Mutex::new(())), std::thread::current().id());
    let shut = gate.clone();
    // 書いたことを知らせた所で止める。書く列は、それが済むまで終わらない
    let wake = Arc::new(move || {
        let _ = sender.send(());
        if std::thread::current().id() != screen {
            drop(shut.lock());
        }
    });
    let session = Session::with_engine(&paths, vec!["a.txt".into()], wake, Box::new(host::engine_of));
    let mut r = Running { session, host: FakeHost::default(), woken, dir };
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt" && !s.editor().is_opening());
    let closed = gate.lock().expect("gate");
    r.keys("y C-x C-s");
    assert!(!r.session.shut_down(), "まだ書いている");
    drop(closed);
    r.end();
    assert_eq!(fs::read_to_string(r.dir.path().join("a.txt")).expect("read").trim_end(), "yx");
}

/// 起動を終えたばかりで、まだ受け取っていないエンジンも、画面のスレッドでは消さない。
#[test]
fn an_engine_that_was_never_received_leaves_in_the_background() {
    let (sender, log) = channel();
    let (open, gate) = channel();
    let gate = Arc::new(std::sync::Mutex::new(gate));
    let screen = std::thread::current().id();
    let mut starts = 0;
    let choose: ChooseEngine = Box::new(move |_, _| {
        starts += 1;
        let (log, gate, is_first) = (sender.clone(), gate.clone(), starts == 1);
        Ok(Some(Box::new(move |_| {
            Ok(if is_first {
                Box::new(Stuck { log, gate, screen }) as Box<dyn Engine + Send>
            } else {
                Box::new(Shout)
            })
        })))
    });
    let mut r = start_with(&[], &[], choose);
    r.woken.recv_timeout(crate::LIMIT).expect("起動の知らせ");
    r.run("mozc-restart");
    let (what, thread) = log.recv_timeout(crate::LIMIT).expect("消え始め");
    assert_eq!(what, "消え始めた");
    assert_ne!(thread, screen, "画面を止める");
    open.send(()).expect("open");
    r.until("起動し直し", |s| s.editor().message() == Some("Input method restarted"));
}

/// 終える前に、動かしている子を片付ける。待たずに終わると、子の起こしたものが残る OS がある。
#[test]
fn shutting_down_waits_for_the_children_to_end() {
    let mut r = start(&[], &[]);
    r.run("shell");
    r.until("シェルの始まり", |s| s.editor().buffer().text().len() > 1);
    let line = if cfg!(windows) { "ping -n 300 127.0.0.1" } else { "sleep 300" };
    line.chars().for_each(|c| _ = r.session.handle(Input::Text(c.into()), &mut r.host));
    r.keys("Enter");
    r.end();
    r.session.poll(&mut r.host);
    assert!(r.text().contains("Process finished"), "{}", r.text());
}

#[test]
fn searching_files_and_going_to_a_match() {
    let mut r = start(&[("a.txt", "one\n"), ("b.txt", "x\nsome one\n")], &["a.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    // 保存してから探す
    r.keys("o n e Space M-x g r e p Enter C-a C-k o n e Enter Enter Enter y");
    r.until("検索の終わり", |s| s.editor().message().is_some_and(|m| m.starts_with("Grep finished")));
    let text = r.text();
    let rows: Vec<_> = text.lines().skip(3).collect();
    let end = "Grep finished with 3 matches found (2 files)";
    assert_eq!(rows, ["a.txt:1:one one", "b.txt:2:some one", "", end]);
    r.keys("M-n M-n Enter");
    r.until("読み込み", |s| s.editor().buffer().name == "b.txt");
    assert_eq!(r.session.editor().view().cursor(), "x\nsome ".len());
}

#[test]
fn picking_a_project_file() {
    let mut r = start(&[("a.txt", "a"), ("notes.md", "n")], &["a.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    r.keys("C-x p f n o t");
    r.until("一覧", |s| {
        let frame = s.frame(&editor::Cells { tab_width: 4 });
        matches!(frame.bottom, Bottom::Prompt { popup, .. } if popup.items == ["notes.md"])
    });
    r.keys("Enter");
    r.until("読み込み", |s| s.editor().buffer().name == "notes.md");
}

#[test]
fn what_was_learned_is_there_next_time() {
    let mut r = start(&[("a.txt", "one\ntwo\n")], &["a.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    r.keys("C-n C-f C-x r m C-x C-c");
    assert!(r.session.take_requests().contains(&Request::Quit));
    r.end();

    let root = r.dir.path().to_owned();
    let paths = Paths { config: root.clone(), home: root.clone(), current: root, program: None, mozc: None };
    let (sender, woken) = channel();
    r.woken = woken;
    r.session = Session::start(&paths, vec!["a.txt".into()], Arc::new(move || _ = sender.send(())));
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    assert_eq!(r.session.editor().view().cursor(), 5);
    r.keys("C-c b");
    assert!(r.text().starts_with("  a.txt  "), "{}", r.text());
}

#[test]
fn colours_changed_by_the_user_are_used() {
    let colors = r##"{"nord": {"ui": {"cursor": "#ff0000"}}, "nrod": {}}"##;
    let mut r = start(&[("config.json", r#"{"theme": "nord"}"#), ("color-config.json", colors)], &[]);
    let cursor = r.session.editor().settings().theme().color(style::Part::Cursor);
    assert_eq!(cursor, style::Color(0xFF00_00FF));
    r.until("知らせ", |s| s.editor().message() == Some("color-config.json: nrod: unknown theme"));
}

fn content(s: &Session, name: &str) -> String {
    let found = s.editor().buffers().find(|(_, b)| b.name == name);
    found.map(|(_, b)| b.text().to_string()).unwrap_or_default()
}

#[test]
fn nothing_overtakes_the_keys_held_for_the_engine() {
    let (engine, go) = slow_engine();
    let mut r = start_with(&[("a.txt", ""), ("b.txt", "")], &["a.txt", "b.txt"], engine);
    r.until("読み込み", |s| s.editor().buffer().name == "b.txt");
    r.keys("C-\\ x y");
    let a = r.session.editor().buffers().find(|(_, b)| b.name == "a.txt").expect("a.txt").0;
    let tab = Input::Press { window: None, action: Action::Show(a) };
    let _ = r.session.handle(tab, &mut r.host);
    r.keys("z");
    r.run("newline");
    go.send(()).expect("engine");
    r.until("起動", Session::is_composer_on);
    assert_eq!((content(&r.session, "b.txt"), content(&r.session, "a.txt")), ("XY".into(), "Z\n".into()));
}

#[test]
fn turning_the_input_method_on_while_a_file_opens() {
    let (engine, go) = slow_engine();
    let mut r = start_with(&[("a.txt", "")], &["a.txt"], engine);
    r.keys("a C-\\ q r");
    go.send(()).expect("engine");
    r.until("文字", |s| content(s, "a.txt").len() == 3);
    assert_eq!(content(&r.session, "a.txt"), "aQR");
    assert!(r.session.is_composer_on());

    let mut r = start_with(&[("a.txt", "")], &["a.txt"], Box::new(|_, _| Ok(None)));
    r.keys("C-\\");
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    assert_eq!(r.session.take_requests(), [Request::ToggleOsInputMethod]);
}

#[test]
fn typing_ahead_waits_for_the_file() {
    let mut r = start(&[("a.txt", "a"), ("b.txt", "b")], &["a.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    r.keys("C-x C-f b . t x t Enter x C-e C-x h");
    assert_eq!(r.text(), "a", "まだ開いていない間の打鍵は、前のファイルに入れない");
    r.until("読み込み", |s| !s.editor().is_opening());
    assert_eq!(r.text(), "xb");
    assert!(r.session.editor().view().is_mark_active());
}

#[test]
fn opening_can_be_cancelled() {
    let mut r = start(&[("a.txt", "a")], &["a.txt"]);
    r.keys("x C-g y");
    assert_eq!((r.session.editor().buffer().name.as_str(), r.text().as_str()), ("*scratch*", "y"));
}

/// 前のキーがまだ効いていない状態を見て、変換に回してはいけない。
#[test]
fn keys_typed_ahead_reach_the_engine_only_as_text() {
    let mut r = start_with(&[("a.txt", "one")], &[], instant_engine());
    r.keys("C-\\");
    r.until("起動", Session::is_composer_on);
    r.keys("C-x C-f a . t x t Enter C-x h z");
    r.until("読み込み", |s| s.editor().buffer().name.eq_ignore_ascii_case("a.txt"));
    assert_eq!(r.text(), "Z", "C-x h は全体の選択。h は文字ではなく、z が全体と入れ替わる");
}

#[test]
fn closing_waits_for_the_typed_text_only() {
    let mut r = start(&[("a.txt", "a")], &["a.txt"]);
    let _ = r.session.handle(Input::Host(HostEvent::CloseRequested), &mut r.host);
    assert_eq!(r.session.take_requests(), [Request::Quit], "打った文字が無ければ、すぐに閉じる");

    let mut r = start(&[("a.txt", "a")], &["a.txt"]);
    r.keys("x");
    let _ = r.session.handle(Input::Host(HostEvent::CloseRequested), &mut r.host);
    r.until("問い", |s| s.editor().prompt().is_some());
    assert_eq!((r.text().as_str(), r.session.take_requests().len()), ("xa", 0));
}

/// 隠しても動いていることは、1 度だけ知らせる。
#[test]
fn hiding_is_explained_once() {
    let mut r = start(&[("a.txt", "a"), ("config.json", r#"{ "closeToTray": true }"#)], &["a.txt"]);
    let _ = r.session.handle(Input::Host(HostEvent::CloseRequested), &mut r.host);
    let expected = if platform::HAS_TRAY { Request::Hide } else { Request::Quit };
    assert_eq!(r.session.take_requests(), [expected]);
    assert_eq!([r.session.should_tell_hidden(), r.session.should_tell_hidden()], [true, false]);
    assert!(r.session.shut_down());
    let mut r = start_in(r.dir, &[], Box::new(host::engine_of));
    assert!(!r.session.should_tell_hidden(), "次に起動しても覚えている");
}

/// 開き終わらないファイルがあっても、閉じるときの問いには答えられる。
#[test]
fn the_question_of_closing_is_answered_while_a_file_is_still_opening() {
    // `poll` を呼ぶまで、開き終わらない
    let opening = || {
        let mut r = start(&[("a.txt", "a"), ("b.txt", "b")], &["a.txt"]);
        r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
        r.keys("x C-x C-f C-a C-k");
        let path = r.dir.path().join("b.txt").display().to_string();
        let _ = r.session.handle(Input::Text(path), &mut r.host);
        r.keys("Enter");
        assert!(r.session.editor().is_opening() && r.session.editor().prompt().is_none());
        r
    };
    let mut r = opening();
    let _ = r.session.handle(Input::Host(HostEvent::CloseRequested), &mut r.host);
    assert!(r.session.editor().prompt().is_some());
    r.keys("Escape z");
    assert!(r.session.editor().prompt().is_none(), "やめられる");
    r.until("読み込み", |s| s.editor().buffer().name == "b.txt");
    assert_eq!(r.text(), "zb", "問いを閉じた後に打ったものは、開いてから入る");

    let mut r = opening();
    let _ = r.session.handle(Input::Host(HostEvent::CloseRequested), &mut r.host);
    r.keys("n");
    assert_eq!(r.session.take_requests(), [Request::Quit]);

    // 問いが出る前に打ったものは、答えにならない
    let mut r = opening();
    r.keys("n");
    let _ = r.session.handle(Input::Host(HostEvent::CloseRequested), &mut r.host);
    r.until("問い", |s| s.editor().prompt().is_some());
    assert_eq!((r.text().as_str(), r.session.take_requests().len()), ("nb", 0));
}

/// 待たせている打鍵は、後から出る問いを見ずに打ったもの。上書きの問いは、それを入れ終えて、手が止まってから出す。
#[test]
fn keys_typed_ahead_do_not_answer_a_question() {
    let (engine, go) = slow_engine();
    let mut r = start_with(&[("a.txt", "one")], &["a.txt"], engine);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    let path = r.dir.path().join("a.txt");
    fs::write(&path, "changed by others").expect("write");
    r.keys("x C-x C-s C-\\ y");
    let quiet = Instant::now() + constants::files::QUESTION_PAUSE * 2;
    while let Some(left) = quiet.checked_duration_since(Instant::now()) {
        let _ = r.woken.recv_timeout(left);
        r.session.poll(&mut r.host);
        assert!(r.session.editor().prompt().is_none(), "待たせている打鍵がある間は、尋ねない");
    }
    go.send(()).expect("engine");
    r.until("問い", |s| s.editor().prompt().is_some());
    assert_eq!(r.text(), "xYone");
    assert_eq!(fs::read_to_string(&path).expect("read"), "changed by others");
}

/// 閉じる直前に覚えたものも、書き終えてから終わる。
#[test]
fn the_place_of_the_window_is_kept() {
    let mut r = start(&[("state.json", r#"{"bookmarks": ["/x"]}"#)], &[]);
    assert_eq!(r.session.placement(), None);
    let area = editor::Rect { x: 10., y: 20., width: 640., height: 480. };
    let placement = Placement { screen: Some("s".into()), area, is_maximized: true };
    r.session.remember_placement(placement.clone());
    r.end();
    let again = start_in(r.dir, &[], Box::new(host::engine_of));
    assert_eq!(again.session.placement(), Some(&placement));
    let state = fs::read_to_string(again.dir.path().join("state.json")).expect("read");
    assert!(state.contains("/x"), "{state}");
}

fn instant_engine() -> ChooseEngine {
    let (engine, go) = slow_engine();
    go.send(()).expect("go");
    engine
}

#[test]
fn colours_come_back_when_turned_on_again() {
    let mut r = start(&[("a.rs", "fn a() {}\n"), ("config.json", r#"{"fontLockMode": false}"#)], &["a.rs"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.rs");
    let is_coloured = |s: &Session| {
        let frame = s.frame(&editor::Cells { tab_width: 4 });
        frame.windows[0].rows[0].spans.iter().any(|(_, f)| *f == Face::Keyword)
    };
    assert!(!is_coloured(&r.session));
    r.run("font-lock-mode");
    r.until("色分け", is_coloured);
}

/// 読む仕事は列をふさがないが、前に頼んだ保存は必ず追い越さない。
#[test]
fn a_file_opened_right_after_saving_has_the_saved_text() {
    let mut r = start(&[("a.txt", "a")], &["a.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    for n in 1..20 {
        r.keys("x C-x C-s C-x x g y");
        r.until("読み直し", |s| s.editor().message() == Some("Reverted buffer"));
        assert_eq!(r.text(), "x".repeat(n) + "a");
        r.keys("C-a");
    }
}

#[test]
fn a_file_changed_by_another_program_is_read_again() {
    let mut r = start(&[("a.txt", "one\n")], &["a.txt"]);
    r.until("開く", |s| s.editor().buffer().name == "a.txt");
    let _ = r
        .session
        .handle(Input::Resize { width: 80., height: 25., line_height: 1., sizes: SIZES }, &mut r.host);
    let file = r.dir.path().join("a.txt");
    fs::write(&file, "zero\none\n").expect("write");
    // 見張り始める前に書いたかもしれないので、ウィンドウに戻ったことにもする
    let _ = r.session.handle(Input::Host(HostEvent::Activated(true)), &mut r.host);
    r.until("読み直す", |s| s.editor().buffer().text().to_string() == "zero\none\n");
    fs::write(&file, "watched\n").expect("write");
    r.until("気付く", |s| s.editor().buffer().text().to_string() == "watched\n");
}

#[test]
fn the_files_of_the_last_run_come_back() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("a.txt");
    fs::write(&path, "one\n").expect("write");
    let layout = serde_json::json!({ "file": path });
    let state = serde_json::json!({ "session": { "files": [path], "layout": layout, "focus": 0 } });
    let mut r = start(&[("state.json", &state.to_string())], &[]);
    // 読み終わる前に打った字も、そのファイルに入る
    r.keys("X");
    r.until("読む", |s| s.editor().buffer().name == "a.txt" && !s.editor().is_opening());
    assert_eq!(r.text(), "Xone\n");
}

#[test]
fn headings_arrive_and_follow_the_text() {
    let mut r = start(&[("a.md", "# One\n"), ("b.rs", "fn two() {}\n"), ("c.txt", "x")], &["a.md"]);
    let shows = |s: &Session, wanted: &str| {
        let frame = s.editor().frame(&FakeHost::default());
        let panel = frame.windows.iter().find(|w| w.is_panel);
        panel.is_some_and(|w| w.rows.iter().any(|row| row.text.trim() == wanted))
    };
    r.until("読み込み", |s| s.editor().buffer().name == "a.md");
    r.keys("C-c o s C-x o");
    r.until("見出し", |s| shows(s, "One"));
    r.keys("M-> # Space N e w");
    r.until("足した見出し", |s| shows(s, "New"));
    r.keys("C-x C-f b . r s Enter");
    r.until("別のバッファの見出し", |s| shows(s, "two"));
    r.keys("C-x b a . m d Enter");
    r.until("戻ったバッファの見出し", |s| shows(s, "New"));
    r.keys("C-x C-f c . t x t Enter");
    r.until("見出しの無い種類", |s| shows(s, "No outline for this kind of text"));
}

/// 色分けの途中で落ちても、見出しを待たせたままにしない。落ちた後も、ほかのものは求め続ける。
#[test]
fn an_analysis_that_falls_leaves_nobody_waiting() {
    let dir = tempfile::tempdir().expect("dir");
    fs::write(dir.path().join("a.md"), "# One\n").expect("write");
    let root = dir.path().to_owned();
    let paths = Paths { config: root.clone(), home: root.clone(), current: root, program: None, mozc: None };
    let (sender, woken) = channel();
    let falls = Arc::new(AtomicBool::new(false));
    let (is_to_fall, just_fell) = (falls.clone(), AtomicBool::new(false));
    // 色を知らせた所で落ちる
    let wake = Arc::new(move || {
        let _ = sender.send(());
        let is_analyst = std::thread::current().name() == Some("analyst");
        // 落ちたことの知らせだけは通す。1 度だけ落とすと、前の見出しの知らせで使い切ることがある
        if is_analyst && !just_fell.swap(false, SeqCst) && is_to_fall.load(SeqCst) {
            just_fell.store(true, SeqCst);
            panic!("on purpose");
        }
    });
    let session = Session::with_engine(&paths, vec!["a.md".into()], wake, Box::new(host::engine_of));
    let mut r = Running { session, host: FakeHost::default(), woken, dir };
    r.until("読み込み", |s| s.editor().buffer().name == "a.md");
    r.keys("C-c o s C-x o");
    r.until("見出し", |s| panel_rows(s).contains(&"One".to_owned()));
    falls.store(true, SeqCst);
    r.keys("x");
    r.until("見出しは無いという答え", |s| {
        panel_rows(s).iter().any(|row| row.starts_with("No outline"))
    });
    falls.store(false, SeqCst);
    r.keys("Backspace");
    r.until("次の見出し", |s| panel_rows(s).contains(&"One".to_owned()));
}

/// サイドバーに見えている行。
fn panel_rows(s: &Session) -> Vec<String> {
    let frame = s.editor().frame(&FakeHost::default());
    let panels = frame.windows.into_iter().filter(|w| w.is_panel);
    panels.flat_map(|w| w.rows).map(|row| row.text.trim().to_owned()).collect()
}

/// 一覧、作る、プロジェクト、git を、本物のフォルダで通す。
#[test]
fn the_sidebars_work_on_a_real_folder() {
    let mut r = start(&[("a.txt", "x")], &["a.txt"]);
    let made =
        std::process::Command::new("git").args(["init", "-q", "-b", "main"]).current_dir(&r.dir).status();
    assert!(made.expect("git").success());
    r.until("開く", |s| s.editor().buffer().name == "a.txt");
    r.keys("C-c w");
    r.until("一覧", |s| panel_rows(s).iter().any(|row| row == "a.txt"));
    r.keys("c b . t x t Enter");
    r.until("作って開く", |s| s.editor().buffer().name == "b.txt");
    assert!(r.dir.path().join("b.txt").is_file());
    r.keys("C-c g");
    r.until("変わったファイル", |s| {
        let rows = panel_rows(s);
        ["main", "▾ Changes", "a.txt", "b.txt"].iter().all(|name| rows.iter().any(|row| row == name))
    });
}

/// ファイルを指定して起動したら、前の状態は開かず、書き換えもしない。
#[test]
fn a_file_on_the_command_line_leaves_the_last_run_alone() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("old.txt");
    fs::write(&path, "old").expect("write");
    let layout = serde_json::json!({ "file": path });
    let state = serde_json::json!({ "session": { "files": [path], "layout": layout, "focus": 0 } });
    let mut r = start(&[("state.json", &state.to_string()), ("a.txt", "x")], &["a.txt"]);
    r.until("開く", |s| s.editor().buffer().name == "a.txt");
    assert!(!r.session.editor().buffers().any(|(_, b)| b.name == "old.txt"));
    let _ = r.session.handle(Input::Host(HostEvent::CloseRequested), &mut r.host);
    // 書くのは裏なので、終わりを待ってから見る
    r.end();
    let kept = fs::read_to_string(r.dir.path().join("state.json")).expect("read");
    let kept: serde_json::Value = serde_json::from_str(&kept).expect("json");
    assert_eq!(kept["session"], state["session"]);
}

/// 起動のときに黙っていたわけは、使おうとしたときに 1 度だけ言う。
#[test]
fn mozc_without_its_helper_is_explained_when_it_is_wanted() {
    let mut r = start(&[("config.json", r#"{"japaneseInputMethod": "mozc"}"#)], &[]);
    let is_told = |r: &Running| r.session.editor().message().is_some_and(|m| m.contains("mozc-helper-path"));
    r.keys("C-\\");
    assert_eq!(r.session.take_requests(), [Request::ToggleOsInputMethod], "OS の IME は使える");
    assert!(is_told(&r), "{:?}", r.session.editor().message());
    r.keys("a C-\\");
    assert!(!is_told(&r), "{:?}", r.session.editor().message());
}

/// ファイルを指定せずに始めたら、案内を見せる。前のファイルに戻るなら、見せない。
#[test]
fn the_welcome_page_is_shown_only_when_nothing_is_open() {
    let on = ("config.json", r#"{"showStartupScreen": true}"#);
    let mut r = start(&[on], &[]);
    r.until("案内", |s| s.editor().buffer().text().to_string().contains("Open a file"));
    assert_eq!(r.session.editor().buffer().name, "*elecxide*");
    let mut r = start(&[on, ("a.txt", "x")], &["a.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    let file = r.dir.path().join("a.txt").display().to_string();
    let state = serde_json::json!({ "session": { "files": [file], "layout": { "file": file }, "focus": 0 } });
    let r = start(&[on, ("a.txt", "x"), ("state.json", &state.to_string())], &[]);
    assert!(r.session.editor().buffers().all(|(_, b)| b.name != "*elecxide*"));
}

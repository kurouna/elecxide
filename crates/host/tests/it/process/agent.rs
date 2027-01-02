//! エージェントのプロセスとの、行のやり取り。

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use agent::{Act, Driver, Event};
use constants::agent::{ERRORS_KEPT, LINE_MAX_BYTES};
use constants::process::BATCH_BYTES;
use editor::{Order, Reply, Request, Task};
use host::process::agent::run;
use host::process::control::Control;
use host::worker::running::Running;
use host::worker::tasks::have_ended;

/// 届いた行を、そのまま報告する。`stop` で始まる行なら、続きをわけにして、話すのをやめる。
struct Echo;

impl Driver for Echo {
    fn begin(&mut self) -> Vec<Act> {
        vec![Act::Write("hello".into())]
    }

    fn hear(&mut self, line: &str) -> Vec<Act> {
        if line == "done" {
            vec![Act::Done, Act::Report(Event::Failed("too late".into()))]
        } else if let Some(reason) = line.strip_prefix("stop ") {
            vec![Act::GiveUp(reason.into()), Act::Report(Event::Failed("too late".into()))]
        } else {
            vec![Act::Report(Event::Failed(line.into()))]
        }
    }

    fn tell(&mut self, order: agent::Order) -> Vec<Act> {
        let agent::Order::Say(text) = order else { return Vec::new() };
        vec![Act::Write(text)]
    }
}

/// 1 行届くたびに、長い返事を書く。
struct Chatter;

impl Driver for Chatter {
    fn begin(&mut self) -> Vec<Act> {
        Vec::new()
    }

    fn hear(&mut self, _: &str) -> Vec<Act> {
        vec![Act::Write("x".repeat(1024 * 1024))]
    }

    fn tell(&mut self, _: agent::Order) -> Vec<Act> {
        Vec::new()
    }
}

/// 読んだ行の頭に `got` を付けて返す。`bye` で終わる。
const SCRIPT: &str = if cfg!(windows) {
    "@echo off\r\n:next\r\nset line=\r\nset /p line=\r\nif \"%line%\"==\"bye\" (echo oh no>&2& exit /b 7)\r\necho got %line%\r\ngoto next\r\n"
} else {
    "while read -r line; do if [ \"$line\" = bye ]; then echo oh no >&2; exit 7; fi; echo got $line; done\n"
};

struct Talk {
    control: Arc<Control>,
    replies: Receiver<(Reply, bool)>,
    lines: Vec<String>,
    ended: Option<Result<(), String>>,
}

impl Talk {
    fn start(dir: &Path, line: String) -> Self {
        Self::with(Echo, dir, line)
    }

    fn with(mut driver: impl Driver + Send + 'static, dir: &Path, line: String) -> Self {
        let control = Arc::new(Control::default());
        let (sender, replies) = channel();
        let (dir, heard) = (dir.to_owned(), control.clone());
        thread::spawn(move || {
            run(&line, &dir, &mut driver, &heard, |reply, done| _ = sender.send((reply, done)))
        });
        Self { control, replies, lines: Vec::new(), ended: None }
    }

    fn script(dir: &Path, script: &str) -> Self {
        let file = dir.join(if cfg!(windows) { "agent.cmd" } else { "agent.sh" });
        fs::write(&file, script).expect("write");
        Self::start(
            dir,
            if cfg!(windows) {
                format!("\"{}\"", file.display())
            } else {
                format!("sh '{}'", file.display())
            },
        )
    }

    fn say(&self, text: &str) {
        self.control.tell(Order::Agent(agent::Order::Say(text.into())));
    }

    fn until(&mut self, is_enough: impl Fn(&Self) -> bool) {
        let limit = Instant::now() + crate::LIMIT;
        while !is_enough(self) {
            let left = limit.saturating_duration_since(Instant::now());
            match self.replies.recv_timeout(left).unwrap_or_else(|e| panic!("{e}: {:?}", self.lines)) {
                (Reply::Agent(events), false) => {
                    self.lines.extend(events.into_iter().map(|event| match event {
                        Event::Failed(line) => line,
                        other => panic!("{other:?}"),
                    }))
                }
                (Reply::Ended(how), true) => self.ended = Some(how),
                other => panic!("{other:?}"),
            }
        }
    }
}

#[test]
fn lines_go_both_ways_until_it_ends() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut talk = Talk::script(dir.path(), SCRIPT);
    talk.until(|t| !t.lines.is_empty());
    // 続けて送ると、`set /p` は 2 行を 1 度に読んでしまう
    talk.say("one");
    talk.until(|t| t.lines.len() == 2);
    talk.say("two");
    talk.until(|t| t.lines.len() == 3);
    assert_eq!(talk.lines, ["got hello", "got one", "got two"]);
    talk.say("bye");
    talk.until(|t| t.ended.is_some());
    // 頼まないのに終わったら、わけも分かる
    let Some(Err(reason)) = talk.ended else { panic!("{:?}", talk.ended) };
    assert!(reason.contains("(exit code 7)") && reason.ends_with("oh no"), "{reason}");
}

/// 1 行がまとめて渡す量より長くても、読むのを止めたままにならない。
#[test]
fn a_very_long_line_arrives_whole() {
    let dir = tempfile::tempdir().expect("temp dir");
    let long = "あ".repeat(BATCH_BYTES);
    fs::write(dir.path().join("long.txt"), format!("{long}\r\nend\n")).expect("write");
    let show = if cfg!(windows) { "type long.txt" } else { "cat long.txt" };
    let mut talk = Talk::start(dir.path(), show.into());
    talk.until(|t| t.ended.is_some());
    assert_eq!(talk.lines.iter().map(String::len).collect::<Vec<_>>(), [long.len(), 3]);
}

#[test]
fn it_is_ended_when_asked_or_when_the_driver_gives_up() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut talk = Talk::script(dir.path(), SCRIPT);
    talk.until(|t| !t.lines.is_empty());
    talk.control.stop();
    talk.until(|t| t.ended.is_some());
    assert_eq!(talk.ended, Some(Ok(())));

    let wait = if cfg!(windows) { "ping -n 300 127.0.0.1 >nul" } else { "sleep 300" };
    let mut talk = Talk::start(dir.path(), format!("echo stop enough&&{wait}"));
    let started = Instant::now();
    talk.until(|t| t.ended.is_some());
    assert_eq!(talk.ended, Some(Err("enough".into())));
    assert!(started.elapsed() < Duration::from_secs(100), "終わるのを待たない");
}

#[test]
fn what_cannot_be_started_tells_why() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut talk = Talk::start(dir.path(), "no-such-agent-here --acp".into());
    talk.until(|t| t.ended.is_some());
    assert!(
        matches!(&talk.ended, Some(Err(reason)) if reason.contains("no-such-agent-here")),
        "{:?}",
        talk.ended
    );
    // 開いているファイルの隣に置かれた、同じ名前のものは動かさない
    if cfg!(windows) {
        fs::write(dir.path().join("planted.cmd"), "@echo planted").expect("write");
        let mut talk = Talk::start(dir.path(), "planted".into());
        talk.until(|t| t.ended.is_some());
        assert_eq!(talk.lines, Vec::<String>::new());
    }
}

/// 用が済めば、誤りなしに終わる。相手が終わるのは待たない。
#[test]
fn a_driver_that_is_done_ends_without_an_error() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::write(dir.path().join("said.txt"), "a\ndone\nb\n").expect("write");
    let line =
        if cfg!(windows) { "type said.txt&ping -n 300 127.0.0.1 >nul" } else { "cat said.txt; sleep 300" };
    let mut talk = Talk::start(dir.path(), line.into());
    talk.until(|t| t.ended.is_some());
    assert_eq!((talk.lines, talk.ended), (vec!["a".to_owned()], Some(Ok(()))));
}

/// 同じ会話の記録に 2 つが書かないよう、次を起こす前に、止めたものの後始末を、すべて待つ。
#[test]
fn those_before_are_waited_for() {
    let dir = tempfile::tempdir().expect("temp dir");
    let task = |line: &'static str| Task::Agent {
        connection: agent::Connection::Acp { line: line.into() },
        dir: dir.path().into(),
        opening: agent::Opening::default(),
    };
    let mut running = Running::default();
    let (first, after) = running.add(Request(1), &task("a"));
    assert!(after.is_empty());
    let (second, after) = running.add(Request(2), &task("a"));
    assert!(after.is_empty(), "止めていないものは、待たない");
    first.stop();
    second.stop();
    let (_third, after) = running.add(Request(3), &task("a"));
    assert_eq!(after.len(), 2, "待っている間にやめて、また始めても、初めのものを忘れない");
    assert!(running.add(Request(4), &Task::Translator).1.is_empty(), "ほかの仕事は待たない");
    drop((first, second, after));
    assert!(running.add(Request(5), &task("a")).1.is_empty(), "終わったものは、もう無い");

    let mut talk = Talk::script(dir.path(), SCRIPT);
    talk.until(|t| !t.lines.is_empty());
    let before = || vec![talk.control.clone()];
    assert!(have_ended(before(), Duration::from_millis(50)).is_err(), "動いている");
    talk.control.stop();
    assert_eq!(have_ended(before(), crate::LIMIT), Ok(()));
    // 待った口を持ち続けると、次のものも、終わったものをまた待つ
    let (stopped, _) = running.add(Request(6), &task("a"));
    stopped.stop();
    let (_next, after) = running.add(Request(7), &task("a"));
    assert_eq!(after.len(), 1);
    drop(stopped);
    assert!(have_ended(after, Duration::ZERO).is_ok());
    assert!(running.add(Request(8), &task("a")).1.is_empty());
    assert_eq!(have_ended(Vec::new(), Duration::ZERO), Ok(()));
}

/// 一緒に届いた続きの行を、話すのをやめた後まで読まない。
#[test]
fn nothing_is_heard_after_giving_up() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::write(dir.path().join("said.txt"), "a\nstop first\nb\nstop second\n").expect("write");
    let show = if cfg!(windows) { "type said.txt" } else { "cat said.txt" };
    let mut talk = Talk::start(dir.path(), show.into());
    talk.until(|t| t.ended.is_some());
    assert_eq!((talk.lines, talk.ended), (vec!["a".to_owned()], Some(Err("first".into()))));
}

/// 頼むだけ頼んで返事を読まない相手に、いつまでも付き合わない。
#[test]
fn an_agent_that_does_not_read_is_given_up() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::write(dir.path().join("many.txt"), "ask\n".repeat(200)).expect("write");
    let line =
        if cfg!(windows) { "type many.txt&ping -n 300 127.0.0.1 >nul" } else { "cat many.txt; sleep 300" };
    let mut talk = Talk::with(Chatter, dir.path(), line.into());
    talk.until(|t| t.ended.is_some());
    assert!(matches!(&talk.ended, Some(Err(reason)) if reason.contains("does not read")), "{:?}", talk.ended);
}

/// 改行の来ない行を、いつまでも溜めない。前の行はちゃんと届く。
#[test]
fn an_agent_that_sends_an_endless_line_is_given_up() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut said = b"hello\n".to_vec();
    said.resize(said.len() + LINE_MAX_BYTES + 1, b'x');
    fs::write(dir.path().join("endless.txt"), said).expect("write");
    let line = if cfg!(windows) {
        "type endless.txt&ping -n 300 127.0.0.1 >nul"
    } else {
        "cat endless.txt; sleep 300"
    };
    let mut talk = Talk::start(dir.path(), line.into());
    talk.until(|t| t.ended.is_some());
    assert_eq!(talk.lines, ["hello"]);
    assert!(matches!(&talk.ended, Some(Err(reason)) if reason.contains("too long")), "{:?}", talk.ended);
}

/// エラー出力がいくら多くても止まらず、終わりの方だけを見せる。
#[test]
fn only_the_last_errors_are_told() {
    let dir = tempfile::tempdir().expect("temp dir");
    let errors: String = (0..100_000).map(|i| format!("エラー {i}\n")).collect();
    fs::write(dir.path().join("errors.txt"), errors).expect("write");
    let line = if cfg!(windows) { "type errors.txt>&2&exit 3" } else { "cat errors.txt >&2; exit 3" };
    let mut talk = Talk::start(dir.path(), line.into());
    talk.until(|t| t.ended.is_some());
    let Some(Err(reason)) = talk.ended else { panic!("{:?}", talk.ended) };
    assert!(reason.starts_with("The agent ended (exit code 3):\nエラー 99"), "{reason}");
    assert!(reason.ends_with("エラー 99999") && reason.len() < 2 * ERRORS_KEPT, "{reason}");
}

/// ネットワークの上には触らずに断る。`cmd.exe` は、そこに居られないと、黙って Windows のフォルダで動く。
#[test]
fn a_network_folder_is_refused() {
    if cfg!(windows) {
        let mut talk = Talk::start(Path::new(r"\\elecxide.invalid\share"), "echo here".into());
        talk.until(|t| t.ended.is_some());
        assert!(matches!(&talk.ended, Some(Err(reason)) if reason.contains("network folder")));
        assert_eq!(talk.lines, Vec::<String>::new());
    }
}

/// 動いたまま入力だけを閉じた相手に、読まれない頼みを送り続けない。Windows では、間に立つシェルが口を開けたままにする。
#[cfg(unix)]
#[test]
fn an_agent_that_closes_its_input_is_given_up() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut talk = Talk::start(dir.path(), "exec 0<&-; echo ready; sleep 300".into());
    talk.until(|t| !t.lines.is_empty());
    talk.say("one");
    talk.until(|t| t.ended.is_some());
    assert_eq!(talk.ended, Some(Err("The agent closed its input".into())));
}

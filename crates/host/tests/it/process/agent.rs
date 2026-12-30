//! エージェントのプロセスとの、行のやり取り。

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use agent::{Act, Driver, Event};
use constants::process::BATCH_BYTES;
use editor::{Order, Reply};
use host::process::agent::run;
use host::process::control::Control;

/// 届いた行を、そのまま報告する。
struct Echo;

impl Driver for Echo {
    fn begin(&mut self) -> Vec<Act> {
        vec![Act::Write("hello".into())]
    }

    fn hear(&mut self, line: &str) -> Vec<Act> {
        if line == "stop it" {
            vec![Act::GiveUp("enough".into())]
        } else {
            vec![Act::Report(Event::Failed(line.into()))]
        }
    }

    fn tell(&mut self, order: agent::Order) -> Vec<Act> {
        let agent::Order::Say(text) = order else { return Vec::new() };
        vec![Act::Write(text)]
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
        let control = Arc::new(Control::default());
        let (sender, replies) = channel();
        let (dir, heard) = (dir.to_owned(), control.clone());
        thread::spawn(move || {
            run(&line, &dir, &mut Echo, &heard, |reply, done| _ = sender.send((reply, done)))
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
    let mut talk = Talk::start(dir.path(), format!("echo stop it&&{wait}"));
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

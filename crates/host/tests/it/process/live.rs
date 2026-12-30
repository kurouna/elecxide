//! 元: elecxzy `electron/main/ShellService.ipc.test.ts`

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use editor::{Order, Reply};
use host::process::control::Control;
use host::process::live;

struct Shell {
    control: Arc<Control>,
    replies: Receiver<(Reply, bool)>,
    said: String,
    ended: Option<Result<(), String>>,
}

impl Shell {
    fn start(dir: &Path) -> Self {
        let control = Arc::new(Control::default());
        let (sender, replies) = channel();
        let (dir, heard) = (dir.to_owned(), control.clone());
        thread::spawn(move || {
            live::run(&dir, None, &heard, |reply, done| _ = sender.send((reply, done)));
        });
        Self { control, replies, said: String::new(), ended: None }
    }

    fn line(&self, line: &str) {
        self.control.tell(Order::Line(line.into()));
    }

    fn until(&mut self, is_enough: impl Fn(&Self) -> bool) {
        let limit = Instant::now() + Duration::from_secs(20);
        while !is_enough(self) {
            let left = limit.saturating_duration_since(Instant::now());
            match self.replies.recv_timeout(left).unwrap_or_else(|e| panic!("{e}: {}", self.said)) {
                (Reply::Said(text), false) => self.said.push_str(&text),
                (Reply::Ended(how), true) => self.ended = Some(how),
                other => panic!("{other:?}"),
            }
        }
    }
}

#[test]
fn lines_are_answered_until_the_shell_ends() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::create_dir(dir.path().join("sub")).expect("dir");
    let mut shell = Shell::start(dir.path());
    shell.line("cd sub");
    shell.line(if cfg!(windows) { "echo [%cd%]" } else { "echo [$PWD]" });
    shell.until(|s| s.said.contains("sub]"));
    shell.line("echo 日本語");
    shell.until(|s| s.said.contains("日本語"));
    shell.line("exit");
    shell.until(|s| s.ended.is_some());
    assert_eq!(shell.ended, Some(Ok(())));
}

/// 2 つの流れに書いても、書いた順に届く。
#[test]
fn errors_come_in_the_order_they_were_written() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut shell = Shell::start(dir.path());
    let line = if cfg!(windows) {
        "echo.&for /L %i in (1,1,40) do @(echo o%i& echo e%i>&2)"
    } else {
        "echo; for i in $(seq 40); do echo o$i; echo e$i >&2; done"
    };
    shell.line(line);
    shell.line("exit");
    shell.until(|s| s.ended.is_some());
    let said: Vec<_> =
        shell.said.split_whitespace().filter(|w| w.len() < 4 && w[1..].parse::<u8>().is_ok()).collect();
    let wanted: Vec<_> = (1..=40).flat_map(|i| [format!("o{i}"), format!("e{i}")]).collect();
    assert_eq!(said, wanted);
}

/// 終わりの知らせは、出力をすべて渡した後に届く。
#[test]
fn nothing_is_lost_however_much_is_said() {
    let dir = tempfile::tempdir().expect("temp dir");
    // 終わりを待つ時間のうちに渡せるより、ずっと多い
    let count = 1_000_000;
    std::fs::write(dir.path().join("big.txt"), "0123456\n".repeat(count)).expect("write");
    let mut shell = Shell::start(dir.path());
    shell.line(if cfg!(windows) { "type big.txt" } else { "cat big.txt" });
    shell.line("exit");
    shell.until(|s| s.ended.is_some());
    assert_eq!(shell.said.matches("0123456").count(), count);
}

#[test]
fn stopping_ends_what_the_shell_started() {
    let dir = tempfile::tempdir().expect("temp dir");
    let long = if cfg!(windows) { "ping -n 30 127.0.0.1" } else { "echo 127.0.0.1; sleep 30" };
    let stop: [fn(&Control); 2] = [Control::stop, |control| control.tell(Order::Interrupt)];
    for stop in stop {
        let mut shell = Shell::start(dir.path());
        shell.line(long);
        shell.until(|s| s.said.contains("127.0.0.1"));
        let started = Instant::now();
        stop(&shell.control);
        // `Ctrl+C` を送る手立てが無ければ、代わりに終わらせる
        shell.until(|s| s.ended.is_some());
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}

#[test]
fn a_missing_folder_is_told() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut shell = Shell::start(&dir.path().join("gone"));
    shell.until(|s| s.ended.is_some());
    assert!(shell.ended.is_some_and(|e| e.is_err_and(|e| e.starts_with("Cannot start a shell in "))));
}

#[test]
fn a_shell_stopped_before_it_starts_says_nothing() {
    let said = std::cell::RefCell::new(Vec::new());
    let dir = tempfile::tempdir().expect("temp dir");
    live::run(dir.path(), None, &crate::stopped(), |reply, done| said.borrow_mut().push((reply, done)));
    assert!(matches!(said.into_inner()[..], [(Reply::Ended(Ok(())), true)]));
}

/// `cmd.exe` は、ネットワークの上で起こすと、Windows のフォルダで動き出す。
#[test]
fn a_shell_never_starts_on_a_share() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut shell = Shell::start(&crate::repository::like_a_share(dir.path()));
    shell.until(|s| s.ended.is_some());
    assert!(shell.ended.is_some_and(|e| e.is_err_and(|e| e.ends_with("it is a network folder"))));
}

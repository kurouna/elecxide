//! 元: elecxzy `electron/main/ShellService.ipc.test.ts`

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use constants::process::{BATCH_BYTES, PIPE_GRACE};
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
        let limit = Instant::now() + crate::LIMIT;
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
    // 日本語を読めないシェルなら、読めないと言う
    shell.until(|s| s.said.contains("日本語"));
    let is_read = live::typed("日本語", platform::typed_encoding()).is_ok();
    assert_eq!(shell.said.contains("Not sent"), !is_read, "{}", shell.said);
    shell.line("exit");
    shell.until(|s| s.ended.is_some());
    assert_eq!(shell.ended, Some(Ok(())));
}

/// 書けない文字を `?` に代えると、`del 日本.txt` が、ほかのファイルまで消す。
#[test]
fn a_line_the_shell_cannot_read_is_not_sent() {
    let end = platform::LINE_ENDING;
    assert_eq!(live::typed("del 日本.txt", Some("windows-1252")), Err(vec!['日', '本']));
    assert_eq!(live::typed("del 😀.txt", Some("shift_jis")), Err(vec!['😀']));
    assert_eq!(live::typed("del é.txt", None), Err(vec!['é']), "番号の分からない文字は、別の文字になる");
    assert_eq!(live::typed("éaéüé", None), Err(vec!['é', 'ü']), "同じ文字は 1 度だけ");
    assert_eq!(live::typed("del a?.txt", None), Ok(format!("del a?.txt{end}").into_bytes()));
    assert_eq!(live::typed("日", Some("shift_jis")), Ok([b"\x93\xfa", end.as_bytes()].concat()));

    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("a.txt"), "").expect("write");
    let mut shell = Shell::start(dir.path());
    shell.line(if cfg!(windows) { "del 😀.txt" } else { "rm 😀.txt" });
    shell.line("exit");
    shell.until(|s| s.ended.is_some());
    assert!(shell.said.contains('😀'), "{}", shell.said);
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

/// 渡している間に子が終わっても、そこから受け取る出力まで届く。
#[test]
fn nothing_is_lost_when_the_shell_ends_while_a_batch_is_given() {
    let dir = tempfile::tempdir().expect("temp dir");
    // 1 度に渡す量を少し越えた所で終わると、最後の分は、渡し終えるまで読まれない
    let sizes = (1..=12).map(|n| BATCH_BYTES + n * 512);
    thread::scope(|scope| {
        for size in sizes {
            let dir = dir.path();
            scope.spawn(move || {
                let name = format!("{size}.txt");
                std::fs::write(dir.join(&name), "0123456\n".repeat(size / 8)).expect("write");
                let show = if cfg!(windows) { "type" } else { "cat" };
                let control = Control::default();
                control.tell(Order::Line(format!("{show} {name}&& exit")));
                let said = std::cell::RefCell::new(String::new());
                live::run(dir, None, &control, |reply, _| {
                    if let Reply::Said(text) = reply {
                        said.borrow_mut().push_str(&text);
                        // 子が終わってから待つ時間より長い
                        thread::sleep(PIPE_GRACE + Duration::from_millis(200));
                    }
                });
                assert_eq!(said.into_inner().matches("0123456").count(), size / 8, "{size}");
            });
        }
    });
}

/// 裏に残ったものがいつまでも書き続けても、シェルが終われば終わりとする。
#[test]
fn a_noisy_program_left_behind_does_not_hold_the_end() {
    let dir = tempfile::tempdir().expect("temp dir");
    let go = dir.path().join("go");
    std::fs::write(&go, "").expect("write");
    let mut shell = Shell::start(dir.path());
    shell.line(if cfg!(windows) {
        r#"start /b cmd /c "for /L %i in (1,1,300000000) do @(if not exist go exit) & @echo x""#
    } else {
        "yes x &"
    });
    shell.until(|s| s.said.replace('\r', "").contains("x\nx\nx"));
    shell.line("exit");
    shell.until(|s| s.ended.is_some());
    // 残ったものは、これが無くなれば終わる
    std::fs::remove_file(go).expect("remove");
}

#[test]
fn stopping_ends_what_the_shell_started() {
    let dir = tempfile::tempdir().expect("temp dir");
    let long = match crate::ENDLESS {
        seconds if cfg!(windows) => format!("ping -n {seconds} 127.0.0.1"),
        seconds => format!("echo 127.0.0.1; sleep {seconds}"),
    };
    let stop: [fn(&Control); 2] = [Control::stop, |control| control.tell(Order::Interrupt)];
    for stop in stop {
        let mut shell = Shell::start(dir.path());
        shell.line(&long);
        shell.until(|s| s.said.contains("127.0.0.1"));
        stop(&shell.control);
        // `Ctrl+C` を送る手立てが無ければ、代わりに終わらせる
        shell.until(|s| s.ended.is_some());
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

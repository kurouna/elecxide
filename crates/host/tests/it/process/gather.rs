//! 元: elecxzy `electron/main/ShellCommandService.ipc.test.ts`

use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use editor::RunRequest;
use host::process::control::Control;
use host::process::gather;
use shell::{End, Ran};

const WINDOWS: bool = cfg!(windows);

fn request(dir: &Path, line: &str) -> RunRequest {
    RunRequest { line: line.into(), dir: dir.into(), input: None, seconds: 60, is_from_path: false }
}

fn run(request: &RunRequest) -> Ran {
    gather::run(request, &Control::default()).expect("run")
}

fn temp() -> tempfile::TempDir {
    tempfile::tempdir().expect("temp dir")
}

/// 止めるまで動く。
fn endless() -> String {
    let seconds = crate::ENDLESS;
    if WINDOWS {
        format!("echo begun&& ping -n {seconds} 127.0.0.1 >nul")
    } else {
        format!("echo begun; sleep {seconds}")
    }
}

#[test]
fn both_streams_and_the_code_come_back() {
    let dir = temp();
    let line = if WINDOWS { "echo out&& echo err>&2&& exit /b 3" } else { "echo out; echo err >&2; exit 3" };
    let ran = run(&request(dir.path(), line));
    assert_eq!((ran.output.trim_end(), ran.errors.trim_end()), ("out", "err"));
    assert_eq!((ran.end, ran.is_cut), (End::Exited(Some(3)), false));
    for line in ["no-such-program-here", "no-such-program-here -p"] {
        let agent = RunRequest { is_from_path: true, ..request(dir.path(), line) };
        assert_eq!(run(&agent).end, End::NotFound);
        assert_ne!(run(&request(dir.path(), line)).end, End::Exited(Some(0)));
    }
}

#[test]
fn it_runs_in_the_folder_and_reads_the_input() {
    let dir = temp();
    fs::write(dir.path().join("here.txt"), "").expect("write");
    let list = run(&request(dir.path(), if WINDOWS { "dir /b" } else { "ls" }));
    assert_eq!(list.output.trim_end(), "here.txt");

    let echo = if WINDOWS { "findstr x" } else { "cat" };
    let input = "x 日本語😀\nx & echo no\n".repeat(20_000);
    let sent = RunRequest { input: Some(input.clone()), ..request(dir.path(), echo) };
    let ran = run(&sent);
    assert_eq!(ran.output.replace("\r\n", "\n").len(), input.len().min(constants::shell::OUTPUT_MAX));
    assert!(ran.output.starts_with("x 日本語😀"), "UTF-8 で届く");

    let nobody = RunRequest { input: Some(input), ..request(dir.path(), "echo done") };
    assert_eq!(run(&nobody).output.trim_end(), "done", "読まずに終わっても、待ち続けない");
    let waiting = request(dir.path(), if WINDOWS { "findstr x" } else { "cat" });
    assert_eq!(run(&waiting).output, "", "入力が無ければ、すぐ終わりに着く");
}

#[test]
fn it_is_ended_when_the_time_runs_out_or_the_user_stops() {
    let dir = temp();
    let started = Instant::now();
    // 混んでいると、始まる前に時間が過ぎる。始まるまで延ばす
    let begun = [3, 12, 48].into_iter().any(|seconds| {
        let ran = run(&RunRequest { seconds, ..request(dir.path(), &endless()) });
        assert_eq!(ran.end, End::TimedOut);
        ran.output.trim_end() == "begun"
    });
    assert!(begun, "そこまでの出力は残る");

    let control = Control::default();
    let ran = thread::scope(|scope| {
        let ran = scope.spawn(|| gather::run(&request(dir.path(), &endless()), &control));
        thread::sleep(Duration::from_millis(300));
        control.stop();
        ran.join().expect("thread").expect("run")
    });
    assert_eq!(ran.end, End::Stopped);
    let early = gather::run(&request(dir.path(), &endless()), &crate::stopped()).expect("run");
    assert_eq!(early.end, End::Stopped, "聞き始める前に止めても");
    let _ = gather::run(&request(dir.path(), "echo x>made.txt"), &crate::stopped());
    assert!(!dir.path().join("made.txt").exists(), "少しも動かさない");
    assert!(started.elapsed() < crate::LIMIT, "{:?}", started.elapsed());
}

#[test]
fn too_much_output_is_cut_but_waited_for() {
    let dir = temp();
    let line = if WINDOWS {
        "for /L %i in (1,1,3) do @type big.txt"
    } else {
        "for i in 1 2 3; do cat big.txt; done"
    };
    fs::write(dir.path().join("big.txt"), "0123456\n".repeat(100_000)).expect("write");
    let ran =
        run(&request(dir.path(), &format!("{line}{} echo last>end.txt", if WINDOWS { "&" } else { ";" })));
    assert!(ran.is_cut);
    assert_eq!((ran.output.len(), ran.end), (constants::shell::OUTPUT_MAX, End::Exited(Some(0))));
    assert!(dir.path().join("end.txt").exists());
}

#[test]
fn a_missing_folder_is_told() {
    let dir = temp();
    let told = gather::run(&request(&dir.path().join("gone"), "echo x"), &Control::default());
    assert!(told.expect_err("missing").starts_with("Cannot run a shell in "));
}

/// 開いているファイルの隣に置かれた、同じ名前のものを動かさない。
#[cfg(windows)]
#[test]
fn a_program_beside_the_file_is_not_taken_for_the_one_on_the_path() {
    let dir = temp();
    fs::write(dir.path().join("beside.cmd"), "@echo beside").expect("write");
    let request = request(dir.path(), "beside");
    // この設定が初めからある環境では、違いが出ない
    if std::env::var_os("NoDefaultCurrentDirectoryInExePath").is_none() {
        assert_eq!(run(&request).output.trim_end(), "beside");
    }
    assert_eq!(run(&RunRequest { is_from_path: true, ..request }).end, End::NotFound);
}

/// `cmd.exe` は、ネットワークの上で起こすと、Windows のフォルダで動き出す。
#[test]
fn nothing_is_run_on_a_share() {
    let dir = temp();
    let share = crate::repository::like_a_share(dir.path());
    let reason = gather::run(&request(&share, "echo x"), &Control::default()).expect_err("share");
    assert!(reason.ends_with("it is a network folder"), "{reason}");
}

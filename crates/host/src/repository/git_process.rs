//! git を動かす。何をしてよいかは `git::safety` の規則に従う。

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use constants::git::{OUTPUT_MAX, PIPE_GRACE, POLL, READ_CHUNK, READ_TIMEOUT};
use editor::is_network;
use git::{Operation, Step, reason, safety};
use platform::{Tree, hide_console};

use super::is_self_contained;
use crate::codec;
use crate::search::Stop;

/// 呼んだ側の環境にあると、別の保管庫を触ってしまうもの。
const FOREIGN: &[&str] =
    &["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_COMMON_DIR"];

/// 標準出力か、1 行で伝える失敗の理由。
pub fn run(root: &Path, is_trusted: bool, operation: &Operation, stop: &Stop) -> Result<String, String> {
    if is_network(root) || !root.is_dir() {
        return Err("Not a folder of this computer".into());
    }
    if !is_trusted && !operation.is_read() {
        return Err(safety::NOT_TRUSTED.into());
    }
    if !is_trusted && !is_self_contained(root) {
        return Err(safety::ELSEWHERE.into());
    }
    // 書き込みを途中で止めると、保管庫が中途半端に残る。長すぎるかは、使う人が決める
    let limit = operation.is_read().then_some(READ_TIMEOUT);
    let mut output = Vec::new();
    for step in operation.steps() {
        if !is_trusted && safety::needs_check(&step.args) {
            check(root, stop)?;
        }
        output = one(root, is_trusted, &step, limit, stop)?;
    }
    Ok(match operation {
        // ファイルの中身は、開くときと同じ読み方にする。違うと、変わっていない行まで違いになる
        Operation::Show { .. } => codec::decode(output).content,
        _ => text(&output),
    })
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// 保管庫の設定が、見るだけでも何かを実行しうるなら断る。
fn check(root: &Path, stop: &Stop) -> Result<(), String> {
    let args = safety::LIST_CONFIG.iter().map(|&s| s.to_owned()).collect();
    let step = Step { args, input: None, tells_differences: false };
    let config =
        one(root, false, &step, Some(READ_TIMEOUT), stop).map_err(|_| safety::UNREADABLE.to_owned())?;
    let risky = safety::risky_keys(&text(&config), |path| is_network(path));
    if risky.is_empty() { Ok(()) } else { Err(safety::refusal(&risky)) }
}

fn one(
    root: &Path,
    is_trusted: bool,
    step: &Step,
    limit: Option<Duration>,
    stop: &Stop,
) -> Result<Vec<u8>, String> {
    let mut command = Command::new("git");
    command.args(safety::arguments(&step.args, is_trusted)).current_dir(root);
    // 送るものが無ければ、読みに来たものはすぐ終わりに着く
    command.stdin(if step.input.is_some() { Stdio::piped() } else { Stdio::null() });
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    FOREIGN.iter().for_each(|name| _ = command.env_remove(name));
    // 端末は無いので、尋ねられても答えられない。鍵の管理のウィンドウは使える
    command.env("GIT_TERMINAL_PROMPT", "0").env("LC_ALL", "C");
    if safety::is_read(&step.args) {
        // 見るだけで索引を書き換えると、それを見張っている自分がまた見に行く
        command.env("GIT_OPTIONAL_LOCKS", "0");
    }
    if !is_trusted {
        command.env(safety::NO_FETCH.0, safety::NO_FETCH.1);
    }
    hide_console(&mut command);
    let (mut child, tree) = Tree::spawn(&mut command).map_err(|e| format!("Cannot run git: {e}"))?;
    if let (Some(mut pipe), Some(input)) = (child.stdin.take(), step.input.clone()) {
        // 読まれるのをここで待つと、止められなくなる。途中で終わった git は読まずに閉じるが、理由は後で分かる
        thread::spawn(move || pipe.write_all(input.as_bytes()));
    }
    let (output, errors) = collect(&mut child, &tree, limit, stop)?;
    let status = child.wait().map_err(|e| format!("Cannot run git: {e}"))?;
    if status.success() || step.tells_differences && status.code() == Some(1) {
        Ok(output)
    } else {
        Err(reason(&text(&errors)))
    }
}

/// 1 つの出力を読むのをやめた訳。
enum Pipe {
    Ended,
    TooMuch,
}

/// 1 つの出力を裏で読み続け、読み終えたら `done` に知らせる。
fn read_on(pipe: Option<impl Read + Send + 'static>, done: Sender<Pipe>) -> Arc<Mutex<Vec<u8>>> {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let shared = bytes.clone();
    thread::spawn(move || {
        let mut chunk = vec![0; READ_CHUNK];
        let mut pipe = pipe;
        // 途中で切れても、読めた所までを使う。失敗は終わり方で分かる
        while let Some(Ok(n @ 1..)) = pipe.as_mut().map(|p| p.read(&mut chunk)) {
            let mut bytes = shared.lock().unwrap_or_else(PoisonError::into_inner);
            bytes.extend(&chunk[..n]);
            if bytes.len() > OUTPUT_MAX {
                let _ = done.send(Pipe::TooMuch);
                return;
            }
        }
        // 待つのをやめた後なら、受け取る人がいない
        let _ = done.send(Pipe::Ended);
    });
    bytes
}

/// 2 つの出力を読み終えるまで待つ。長すぎるか、多すぎるか、止められたら、git とその子を終わらせる。
///
/// 裏に残るプログラムをフックが起こすと、git が終わっても出力は閉じない。だから、git の終わりも見る。
fn collect(
    child: &mut Child,
    tree: &Tree,
    limit: Option<Duration>,
    stop: &Stop,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    let (sender, done) = channel();
    let output = read_on(child.stdout.take(), sender.clone());
    let errors = read_on(child.stderr.take(), sender);
    let (started, mut ended) = (Instant::now(), None);
    let mut left = 2;
    let problem = loop {
        if left == 0 || ended.is_some_and(|at: Instant| at.elapsed() > PIPE_GRACE) {
            let read = |bytes: &Mutex<Vec<u8>>| {
                std::mem::take(&mut *bytes.lock().unwrap_or_else(PoisonError::into_inner))
            };
            return Ok((read(&output), read(&errors)));
        }
        match done.recv_timeout(POLL) {
            Ok(Pipe::Ended) => left -= 1,
            Ok(Pipe::TooMuch) => break "Too much output from git",
            Err(RecvTimeoutError::Disconnected) => break "Cannot read what git says",
            Err(RecvTimeoutError::Timeout) if stop.load(Relaxed) => break "Stopped",
            Err(RecvTimeoutError::Timeout) if limit.is_some_and(|limit| started.elapsed() > limit) => {
                break "git did not answer in time";
            }
            Err(RecvTimeoutError::Timeout) if ended.is_none() && matches!(child.try_wait(), Ok(Some(_))) => {
                ended = Some(Instant::now());
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    };
    tree.kill(child);
    let _ = child.wait();
    Err(problem.into())
}

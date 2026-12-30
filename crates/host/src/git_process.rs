//! git を動かす。何をしてよいかは `git::safety` の規則に従う。

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use constants::git::{OUTPUT_MAX, POLL, READ_TIMEOUT, REMOTE_TIMEOUT};
use editor::is_network;
use git::{Operation, Step, reason, safety};
use platform::hide_console;

use crate::search::Stop;

/// 呼んだ側の環境にあると、別の保管庫を触ってしまうもの。
const FOREIGN: &[&str] =
    &["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_COMMON_DIR"];

/// 標準出力か、1 行で伝える失敗の理由。
pub fn run(root: &Path, is_trusted: bool, operation: &Operation, stop: &Stop) -> Result<String, String> {
    if is_network(&root.to_string_lossy()) || !root.is_dir() {
        return Err("Not a folder of this computer".into());
    }
    if !is_trusted && !operation.is_read() {
        return Err(safety::NOT_TRUSTED.into());
    }
    let limit = if operation.is_remote() { REMOTE_TIMEOUT } else { READ_TIMEOUT };
    let mut output = String::new();
    for step in operation.steps() {
        if !is_trusted && safety::needs_check(&step.args) {
            check(root, stop)?;
        }
        output = one(root, is_trusted, &step, limit, stop)?;
    }
    Ok(output)
}

/// 保管庫の設定が、見るだけでも何かを実行しうるなら断る。
fn check(root: &Path, stop: &Stop) -> Result<(), String> {
    let args = safety::LIST_CONFIG.iter().map(|&s| s.to_owned()).collect();
    let step = Step { args, input: None, tells_differences: false };
    let config = one(root, false, &step, READ_TIMEOUT, stop).map_err(|_| safety::UNREADABLE.to_owned())?;
    let risky = safety::risky_keys(&config);
    if risky.is_empty() { Ok(()) } else { Err(safety::refusal(&risky)) }
}

fn one(root: &Path, is_trusted: bool, step: &Step, limit: Duration, stop: &Stop) -> Result<String, String> {
    let mut command = Command::new("git");
    command.args(safety::arguments(&step.args, is_trusted)).current_dir(root);
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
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
    let mut child = command.spawn().map_err(|e| format!("Cannot run git: {e}"))?;
    if let Some(mut input) = child.stdin.take() {
        // 途中で終わった git は、読まずに閉じる。その理由は後で分かる
        let _ = input.write_all(step.input.as_deref().unwrap_or_default().as_bytes());
    }
    let (output, errors) = collect(&mut child, limit, stop)?;
    let status = child.wait().map_err(|e| format!("Cannot run git: {e}"))?;
    if status.success() || step.tells_differences && status.code() == Some(1) {
        Ok(output)
    } else {
        Err(reason(&errors))
    }
}

/// 2 つの出力を終わりまで読む。長すぎるか、多すぎるか、止められたら、git を終わらせる。
fn collect(child: &mut Child, limit: Duration, stop: &Stop) -> Result<(String, String), String> {
    let (sender, done) = channel();
    let pipes: [Option<Box<dyn Read + Send>>; 2] = [
        child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>),
        child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>),
    ];
    for (index, pipe) in pipes.into_iter().enumerate() {
        let sender = sender.clone();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            // 途中で切れても、読めた所までを使う。失敗は終わり方で分かる
            let _ = pipe.map(|pipe| pipe.take(OUTPUT_MAX + 1).read_to_end(&mut bytes));
            // 待つのをやめた後なら、受け取る人がいない
            let _ = sender.send((index, bytes));
        });
    }
    let started = Instant::now();
    let mut read = [String::new(), String::new()];
    let mut left = read.len();
    let problem = loop {
        match done.recv_timeout(POLL) {
            Ok((_, bytes)) if bytes.len() as u64 > OUTPUT_MAX => break "Too much output from git",
            Ok((index, bytes)) => {
                read[index] = String::from_utf8_lossy(&bytes).into_owned();
                left -= 1;
            }
            Err(RecvTimeoutError::Timeout) if stop.load(Relaxed) => break "Stopped",
            Err(RecvTimeoutError::Timeout) if started.elapsed() > limit => break "git did not answer in time",
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break "git stopped answering",
        }
        if left == 0 {
            let [output, errors] = read;
            return Ok((output, errors));
        }
    };
    // もう終わっていれば、することが無い
    let _ = child.kill();
    let _ = child.wait();
    Err(problem.into())
}

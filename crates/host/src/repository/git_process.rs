//! git を動かす。何をしてよいかは `git::safety` の規則に従う。

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use constants::git::{OUTPUT_MAX, READ_TIMEOUT};
use editor::is_network;
use git::{Operation, Step, reason, safety};

use super::is_self_contained;
use crate::codec;
use crate::process::control::Control;
use crate::process::gather::{Finish, Limits, gather};

/// 呼んだ側の環境にあると、別の保管庫を触ってしまうもの。
const FOREIGN: &[&str] =
    &["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_COMMON_DIR"];

/// 標準出力か、1 行で伝える失敗の理由。
pub fn run(
    root: &Path,
    is_trusted: bool,
    operation: &Operation,
    control: &Control,
) -> Result<String, String> {
    if is_network(root) || !root.is_dir() {
        return Err("Not a folder of this computer".into());
    }
    if !is_trusted && !operation.is_read() {
        return Err(safety::NOT_TRUSTED.into());
    }
    if !is_trusted && !is_self_contained(root, &|| control.is_stopped()) {
        if control.is_stopped() {
            return Err("Canceled".into());
        }
        return Err(safety::ELSEWHERE.into());
    }
    // 書き込みを途中で止めると、保管庫が中途半端に残る。長すぎるかは、使う人が決める
    let limit = operation.is_read().then_some(READ_TIMEOUT);
    let mut output = Vec::new();
    for step in operation.steps() {
        if !is_trusted && safety::needs_check(&step.args) {
            check(root, control)?;
        }
        output.extend(one(root, is_trusted, &step, limit, control)?);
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
fn check(root: &Path, control: &Control) -> Result<(), String> {
    let args = safety::LIST_CONFIG.iter().map(|&s| s.to_owned()).collect();
    let step = Step { args, input: None, tells_differences: false };
    let config =
        one(root, false, &step, Some(READ_TIMEOUT), control).map_err(|reason| safety::unreadable(&reason))?;
    let risky = safety::risky_keys(&text(&config), |path| is_network(path));
    if risky.is_empty() { Ok(()) } else { Err(safety::refusal(&risky)) }
}

fn one(
    root: &Path,
    is_trusted: bool,
    step: &Step,
    limit: Option<Duration>,
    control: &Control,
) -> Result<Vec<u8>, String> {
    let mut command = Command::new("git");
    command.args(safety::arguments(&step.args, is_trusted)).current_dir(root);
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
    let limits = Limits { time: limit, bytes: OUTPUT_MAX, ends_when_full: true, keeps_children: true };
    let gathered = gather(command, step.input.clone(), false, &limits, control)
        .map_err(|e| format!("Cannot run git: {e}"))?;
    let code = match gathered.finish {
        Finish::Exited(code) => code,
        Finish::Stopped => return Err("Stopped".into()),
        Finish::TimedOut => return Err("git did not answer in time".into()),
        Finish::TooMuch => return Err("Too much output from git".into()),
    };
    if code == Some(0) || step.tells_differences && code == Some(1) {
        Ok(gathered.output)
    } else {
        Err(reason(&text(&gathered.errors)))
    }
}

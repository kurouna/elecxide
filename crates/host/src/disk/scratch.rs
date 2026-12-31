//! ほかのプログラムに渡すものを置く、自分だけのフォルダ。使い終えたら消える。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use constants::APP_NAME;

/// 名前に入れる、当てられないバイト。
const SECRET: usize = 16;

pub struct Scratch(PathBuf);

impl Scratch {
    /// `within` の下に作る。前に残したもので、`kept` より古いものは、このときに片付ける。片付けを呼ぶ人に任せると、忘れた所の分が残り続ける。
    pub fn new(within: &Path, kept: Duration) -> io::Result<Self> {
        sweep(within, kept);
        let path = within.join(prefix() + &platform::secret_text::<SECRET>()?);
        platform::create_private_dir(&path)?;
        Ok(Self(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// 消さずに残す。渡した相手がいつ読み終えるか分からないときに使い、後の `new` に任せる。
    pub fn keep(self) {
        std::mem::forget(self);
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // 消せなければ、後の `new` が消す
        let _ = platform::patiently(|| fs::remove_dir_all(&self.0));
    }
}

/// `within` の下に残っているもののうち、作ってから `kept` が過ぎたものを消す。
fn sweep(within: &Path, kept: Duration) {
    let is_ours = |name: &str| {
        let secret = name.strip_prefix(&prefix());
        secret.is_some_and(|s| s.len() == 2 * SECRET && s.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    for entry in fs::read_dir(within).into_iter().flatten().flatten() {
        if !entry.file_name().to_str().is_some_and(is_ours) {
            continue;
        }
        // リンクの先は見ない
        let Ok(meta) = entry.metadata() else { continue };
        let is_old = || meta.modified().is_ok_and(|at| at.elapsed().is_ok_and(|age| age > kept));
        if meta.is_dir() && is_old() {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn prefix() -> String {
    format!("{APP_NAME}-scratch-")
}

//! ファイルの属する git の作業ツリーを見つける。
//!
//! 今のブランチは `.git/HEAD` を直に読む。git を動かすと、開いただけの保管庫の設定に書かれたコマンドが走りうる。
//! 途中のリンクとネットワークの上は読まない。Windows は触るだけで、相手に認証情報を送る。

use std::fs;
use std::path::{Path, PathBuf};

use constants::git::HEAD_MAX_BYTES;
use editor::{Project, is_network};
use git::Head;

const DOT_GIT: &str = ".git";

/// `dir` を含む作業ツリーのいちばん上。無ければ `dir`。
pub fn root(dir: &Path) -> PathBuf {
    dir.ancestors().find(|d| d.join(DOT_GIT).exists()).unwrap_or(dir).to_owned()
}

pub fn project(dir: &Path) -> Project {
    let root = root(dir);
    let git_dir = git_dir(&root);
    let head = git_dir.as_ref().and_then(|dir| Head::parse(&read_small(&dir.join("HEAD"))?));
    Project { root, git_dir, head }
}

/// 作業ツリーの中身を持つフォルダ。`.git` がファイルなら、書いてある先。
fn git_dir(root: &Path) -> Option<PathBuf> {
    let entry = root.join(DOT_GIT);
    if is_plain_dir(&entry) {
        return Some(entry);
    }
    let content = read_small(&entry)?;
    // 文字のままで確かめる。つないだ後では、ネットワークの上だと分からなくなる
    let target = git::gitdir(&content).filter(|target| !is_network(target))?;
    Some(root.join(target)).filter(|dir| is_plain_dir(dir))
}

fn is_plain_dir(path: &Path) -> bool {
    !is_network(&path.to_string_lossy()) && fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

fn read_small(path: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    (meta.is_file() && meta.len() <= HEAD_MAX_BYTES).then(|| fs::read_to_string(path).ok())?
}

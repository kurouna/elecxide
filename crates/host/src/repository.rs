//! ファイルの属する git の作業ツリーを見つける。
//!
//! 今のブランチは `.git/HEAD` を直に読む。git を動かすと、開いただけの保管庫の設定に書かれたコマンドが走りうる。
//! 途中のリンクとネットワークの上は読まない。Windows は触るだけで、相手に認証情報を送る。

use std::fs;
use std::path::{Path, PathBuf};

use constants::git::{BORROW_DEPTH, CONFIG_MAX_BYTES, HEAD_MAX_BYTES};
use editor::{Project, is_network};
use git::Head;

const DOT_GIT: &str = ".git";

/// `dir` を含む作業ツリーのいちばん上。無ければ `dir`。
pub fn root(dir: &Path) -> PathBuf {
    let is_tree = |dir: &&Path| fs::symlink_metadata(dir.join(DOT_GIT)).is_ok();
    let found = dir.ancestors().find(is_tree).filter(|_| !is_network(&dir.to_string_lossy()));
    found.unwrap_or(dir).to_owned()
}

pub fn project(dir: &Path) -> Project {
    let root = root(dir);
    let git_dir = git_dir(&root);
    let head = git_dir.as_ref().and_then(|dir| Head::parse(&read_small(&dir.join("HEAD"), HEAD_MAX_BYTES)?));
    Project { root, git_dir, head }
}

/// 作業ツリーの中身を持つフォルダ。`.git` がファイルなら、書いてある先。
fn git_dir(root: &Path) -> Option<PathBuf> {
    let entry = root.join(DOT_GIT);
    if is_plain_dir(&entry) {
        return Some(entry);
    }
    let content = read_small(&entry, HEAD_MAX_BYTES)?;
    // 文字のままで確かめる。つないだ後では、ネットワークの上だと分からなくなる
    let target = git::gitdir(&content).filter(|target| !is_network(target))?;
    Some(root.join(target)).filter(|dir| is_plain_dir(dir))
}

fn is_plain_dir(path: &Path) -> bool {
    !is_network(&path.to_string_lossy()) && fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// git に読ませても、この保管庫の中か、この計算機の中のフォルダだけで済むか。
///
/// 作業ツリーのファイルは、git もリンクをたどらずに見る。
pub fn is_self_contained(root: &Path) -> bool {
    let Some(git_dir) = git_dir(root) else { return false };
    let common = match named(&git_dir.join("commondir"), HEAD_MAX_BYTES) {
        Named::Absent => git_dir.clone(),
        Named::Local(paths) if paths.len() == 1 => git_dir.join(&paths[0]),
        _ => return false,
    };
    [&git_dir, &common].into_iter().all(|dir| has_no_links(dir) && has_plain_config(dir))
        && borrows_nearby(&common.join("objects"), BORROW_DEPTH)
}

/// ファイルに 1 行ずつ書いてあるパス。
enum Named {
    Absent,
    Local(Vec<String>),
    /// 読めないか、ネットワークの上を指すか、読み解けない。
    Elsewhere,
}

fn named(path: &Path, limit: u64) -> Named {
    if fs::symlink_metadata(path).is_err() {
        return Named::Absent;
    }
    let Some(content) = read_small(path, limit) else { return Named::Elsewhere };
    let paths = content.lines().filter(|line| !line.is_empty() && !line.starts_with('#'));
    let paths: Vec<_> = paths.map(str::to_owned).collect();
    let is_elsewhere = |path: &String| is_network(path) || path.starts_with('"');
    if paths.iter().any(is_elsewhere) { Named::Elsewhere } else { Named::Local(paths) }
}

fn has_no_links(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else { return false };
    is_plain_dir(dir) && entries.flatten().all(|e| e.file_type().is_ok_and(|kind| !kind.is_symlink()))
}

fn has_plain_config(dir: &Path) -> bool {
    ["config", "config.worktree"].iter().map(|name| dir.join(name)).all(|path| {
        fs::symlink_metadata(&path).is_err()
            || read_small(&path, CONFIG_MAX_BYTES)
                .is_some_and(|config| !git::safety::reads_elsewhere(&config))
    })
}

/// ほかの保管庫から中身を借りているなら、その先も確かめる。
fn borrows_nearby(objects: &Path, depth: usize) -> bool {
    match named(&objects.join("info").join("alternates"), CONFIG_MAX_BYTES) {
        Named::Absent => true,
        Named::Elsewhere => false,
        Named::Local(paths) => {
            depth > 0
                && paths
                    .iter()
                    .map(|path| objects.join(path))
                    .all(|o| is_plain_dir(&o) && borrows_nearby(&o, depth - 1))
        }
    }
}

fn read_small(path: &Path, limit: u64) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    (meta.is_file() && meta.len() <= limit).then(|| fs::read_to_string(path).ok())?
}

//! ファイルの属する git の作業ツリーを見つける。
//!
//! 今のブランチは `.git/HEAD` を直に読む。git を動かすと、開いただけの保管庫の設定に書かれたコマンドが走りうる。
//! 途中のリンクとネットワークの上は読まない。Windows は触るだけで、相手に認証情報を送る。

pub mod git_process;

use std::path::{Path, PathBuf};

use constants::git::{BORROW_DEPTH, CONFIG_MAX_BYTES, HEAD_MAX_BYTES};
use editor::{Project, is_network};
use git::Head;

use crate::local;

const DOT_GIT: &str = ".git";

/// `dir` を含む作業ツリーのいちばん上。無ければ `dir`。
pub fn root(dir: &Path) -> PathBuf {
    let is_tree = |dir: &&Path| local::metadata(&dir.join(DOT_GIT)).is_some();
    dir.ancestors().find(is_tree).unwrap_or(dir).to_owned()
}

pub fn project(dir: &Path) -> Project {
    let root = root(dir);
    let git_dir = git_dir(&root);
    let head = git_dir.as_ref().and_then(|dir| Head::parse(&local::read(&dir.join("HEAD"), HEAD_MAX_BYTES)?));
    Project { root, git_dir, head }
}

/// 作業ツリーの中身を持つフォルダ。`.git` がファイルなら、書いてある先。
fn git_dir(root: &Path) -> Option<PathBuf> {
    let entry = root.join(DOT_GIT);
    if local::is_dir(&entry) {
        return Some(entry);
    }
    local::dir_at(root, git::gitdir(&local::read(&entry, HEAD_MAX_BYTES)?)?)
}

/// いくつかの作業ツリーが分け合う中身の置き場所。分け合っていなければ `git_dir`。確かめられなければ `None`。
fn common_dir(git_dir: &Path) -> Option<PathBuf> {
    match named(&git_dir.join("commondir"), HEAD_MAX_BYTES) {
        Named::Absent => Some(git_dir.to_owned()),
        Named::Local(paths) if paths.len() == 1 => local::dir_at(git_dir, &paths[0]),
        _ => None,
    }
}

/// `dir` を含む作業ツリーと、そこだけで除くものを書いたファイル。
pub fn excludes(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let root = root(dir);
    let file = local::dir_at(&common_dir(&git_dir(&root)?)?, "info")?.join("exclude");
    local::metadata(&file).is_some_and(|m| m.is_file()).then_some((root, file))
}

/// git に読ませても、この保管庫の中か、この計算機の中のフォルダだけで済むか。
///
/// 作業ツリーのファイルは、git もリンクをたどらずに見る。大きな保管庫では時間が掛かる。`stop` が真を返したら、やめて偽。
pub fn is_self_contained(root: &Path, stop: &dyn Fn() -> bool) -> bool {
    let Some(git_dir) = git_dir(root) else { return false };
    let Some(common) = common_dir(&git_dir) else { return false };
    // たいていは同じフォルダ。大きな保管庫を 2 度たどらない
    let is_apart = git_dir != common;
    local::has_no_links(&common, stop)
        && (!is_apart || local::has_no_links(&git_dir, stop))
        && [&git_dir, &common].into_iter().all(|dir| has_plain_config(dir))
        && borrows_nearby(&common.join("objects"), BORROW_DEPTH, stop)
}

/// ファイルに 1 行ずつ書いてあるパス。
enum Named {
    Absent,
    Local(Vec<String>),
    /// 読めないか、ネットワークの上を指すか、読み解けない。
    Elsewhere,
}

fn named(path: &Path, limit: u64) -> Named {
    if local::is_absent(path) {
        return Named::Absent;
    }
    let Some(content) = local::read(path, limit) else { return Named::Elsewhere };
    let paths = content.lines().filter(|line| !line.is_empty() && !line.starts_with('#'));
    let paths: Vec<_> = paths.map(str::to_owned).collect();
    let is_elsewhere = |path: &String| is_network(path) || path.starts_with('"');
    if paths.iter().any(is_elsewhere) { Named::Elsewhere } else { Named::Local(paths) }
}

fn has_plain_config(dir: &Path) -> bool {
    ["config", "config.worktree"].iter().map(|name| dir.join(name)).all(|path| {
        local::is_absent(&path)
            || local::read(&path, CONFIG_MAX_BYTES)
                .is_some_and(|config| !git::safety::reads_elsewhere(&config))
    })
}

/// ほかの保管庫から中身を借りているなら、その先も確かめる。
fn borrows_nearby(objects: &Path, depth: usize, stop: &dyn Fn() -> bool) -> bool {
    match named(&objects.join("info").join("alternates"), CONFIG_MAX_BYTES) {
        Named::Absent => true,
        Named::Elsewhere => false,
        Named::Local(paths) => {
            depth > 0
                && paths.iter().all(|path| {
                    local::dir_at(objects, path)
                        .is_some_and(|o| local::has_no_links(&o, stop) && borrows_nearby(&o, depth - 1, stop))
                })
        }
    }
}

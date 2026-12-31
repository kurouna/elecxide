//! 一緒に配られたものの場所。

use std::path::{Path, PathBuf};

use constants::input_method::{BUNDLED_DIR, HELPER, SOURCE_DIR};
use constants::license::NOTICES;

/// 実行ファイル `program` と一緒に配られた、変換エンジンの helper。無い OS では `None`。
pub fn helper(program: &Path) -> Option<PathBuf> {
    let name = format!("{HELPER}{}", platform::PROGRAM_SUFFIX);
    find(program, &Path::new(BUNDLED_DIR).join(&name), &Path::new(SOURCE_DIR).join(&name))
}

/// 使っているものの、権利の表記。
pub fn notices(program: &Path) -> Option<PathBuf> {
    find(program, NOTICES.as_ref(), NOTICES.as_ref())
}

/// 見るのは、実行ファイルの隣と、`cargo` が組み立てたものならリポジトリの中だけ。
///
/// 上のフォルダを順に探すと、だれでも書ける所 (`C:\` など) に置かれた、よそのプログラムを動かしかねない。
fn find(program: &Path, beside: &Path, in_source: &Path) -> Option<PathBuf> {
    let dir = program.parent()?;
    let in_source = repository_of(dir).map(|root| root.join(in_source));
    [Some(dir.join(beside)), in_source].into_iter().flatten().find(|path| path.is_file())
}

/// `<リポジトリ>/target/release` か `debug` なら、そのリポジトリ。
fn repository_of(dir: &Path) -> Option<&Path> {
    let is =
        |dir: &Path, names: &[&str]| dir.file_name().is_some_and(|n| names.iter().any(|name| n == *name));
    let target = dir.parent().filter(|_| is(dir, &["release", "debug"]))?;
    target.parent().filter(|_| is(target, &["target"]))
}

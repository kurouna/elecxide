//! 同梱している変換エンジンの場所。

use std::path::{Path, PathBuf};

use constants::input_method::{BUNDLED_DIR, HELPER, SOURCE_DIR};

/// 実行ファイル `program` と一緒に配られた helper。無い OS では `None`。
///
/// 見るのは、実行ファイルの隣と、`cargo` が組み立てたものならリポジトリの中だけ。
/// 上のフォルダを順に探すと、だれでも書ける所 (`C:\` など) に置かれた、よそのプログラムを動かしかねない。
pub fn bundled(program: &Path) -> Option<PathBuf> {
    let dir = program.parent()?;
    let beside = dir.join(BUNDLED_DIR);
    let in_source = repository_of(dir).map(|root| root.join(SOURCE_DIR));
    let name = format!("{HELPER}{}", platform::PROGRAM_SUFFIX);
    [Some(beside), in_source].into_iter().flatten().map(|dir| dir.join(&name)).find(|path| path.is_file())
}

/// `<リポジトリ>/target/release` か `debug` なら、そのリポジトリ。
fn repository_of(dir: &Path) -> Option<&Path> {
    let is =
        |dir: &Path, names: &[&str]| dir.file_name().is_some_and(|n| names.iter().any(|name| n == *name));
    let target = dir.parent().filter(|_| is(dir, &["release", "debug"]))?;
    target.parent().filter(|_| is(target, &["target"]))
}

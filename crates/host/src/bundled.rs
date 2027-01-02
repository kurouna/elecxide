//! 一緒に配られたものの場所。

use std::path::{Path, PathBuf};

use constants::license::NOTICES;
use settings::InputMethod;

use crate::input_method::engines::KINDS;

/// 変換エンジンと、その helper。
pub type Helpers = Vec<(InputMethod, PathBuf)>;

/// 実行ファイル `program` と一緒に配られた、変換エンジンの helper。無い OS もある。
pub fn helpers(program: &Path) -> Helpers {
    let found = KINDS.iter().filter_map(|kind| {
        let name = format!("{}{}", kind.bundle.helper, platform::PROGRAM_SUFFIX);
        let place = |dir: &str| Path::new(dir).join(&name);
        Some((kind.method, find(program, &place(kind.bundle.beside), &place(kind.bundle.in_source))?))
    });
    found.collect()
}

/// 使っているものの、権利の表記。
pub fn notices(program: &Path) -> Option<PathBuf> {
    find(program, NOTICES.as_ref(), NOTICES.as_ref())
}

/// 見るのは、実行ファイルの隣と (macOS の `.app` なら、プログラムでないものの置き場所と)、`cargo` が組み立てたものならリポジトリの中だけ。
///
/// 上のフォルダを順に探すと、だれでも書ける所 (`C:\` など) に置かれた、よそのプログラムを動かしかねない。
fn find(program: &Path, beside: &Path, in_source: &Path) -> Option<PathBuf> {
    let dir = program.parent()?;
    let in_source = repository_of(dir).map(|root| root.join(in_source));
    let in_app = dir.parent().filter(|_| dir.ends_with("Contents/MacOS")).map(|app| app.join("Resources"));
    [Some(dir.join(beside)), in_app.map(|dir| dir.join(beside)), in_source]
        .into_iter()
        .flatten()
        .find(|path| path.is_file())
}

/// `<リポジトリ>/target/release` か `debug` なら、そのリポジトリ。
fn repository_of(dir: &Path) -> Option<&Path> {
    let is =
        |dir: &Path, names: &[&str]| dir.file_name().is_some_and(|n| names.iter().any(|name| n == *name));
    let target = dir.parent().filter(|_| is(dir, &["release", "debug"]))?;
    target.parent().filter(|_| is(target, &["target"]))
}

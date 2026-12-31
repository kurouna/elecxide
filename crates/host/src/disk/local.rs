//! 使う人が選んでいないものを、自分から見に行くときの入口。
//!
//! ネットワークの上には触らず、リンクはたどらない。Windows は触るだけで、相手に認証情報を送る。

use std::fs::{self, File, Metadata};
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use constants::files::MAX_LINKS;
use editor::is_network;

/// 置いてあるものの種類と大きさ。リンクなら、リンクそのもの。
pub fn metadata(path: &Path) -> Option<Metadata> {
    if is_network(path) { None } else { fs::symlink_metadata(path).ok() }
}

pub fn is_dir(path: &Path) -> bool {
    metadata(path).is_some_and(|m| m.is_dir())
}

/// 確かに無いか。触ってはいけないものや、見る権利の無いものは、無いとは言えない。
pub fn is_absent(path: &Path) -> bool {
    !is_network(path) && fs::symlink_metadata(path).is_err_and(|e| e.kind() == ErrorKind::NotFound)
}

/// `limit` より大きければ読まない。
pub fn read(path: &Path, limit: u64) -> Option<String> {
    metadata(path).filter(|m| m.is_file() && m.len() <= limit)?;
    fs::read_to_string(path).ok()
}

/// ファイルに書いてあったパス `written` が指すフォルダ。相対なら `base` から数える。
///
/// 途中の 1 つでもリンクなら `None`。その先がどこかは、触らないと分からない。
pub fn dir_at(base: &Path, written: &str) -> Option<PathBuf> {
    // 文字のままで確かめる。つないだ後では、ネットワークの上だと分からなくなる
    if is_network(written) {
        return None;
    }
    let written = Path::new(written);
    let mut at = base.to_owned();
    for part in written.components() {
        at.push(part);
        if matches!(part, Component::Normal(_)) && !is_dir(&at) {
            return None;
        }
    }
    is_dir(&at).then_some(at)
}

/// `path` のファイルを開く。`base` までは使う人が選んだ道とし、そこから先に 1 つでもリンクがあれば `None`。
///
/// `path` は `..` を畳んだ絶対パス。後でまた開くときも、ここを通す。間に、途中のフォルダがリンクに替わっていることがある。
pub fn open_at(base: &Path, path: &Path) -> Option<(File, Metadata)> {
    let known = base.ancestors().find(|dir| path.starts_with(dir)).map(Path::to_owned);
    let mut at = known.or_else(|| path.ancestors().last().map(Path::to_owned))?;
    for part in path.parent()?.strip_prefix(&at).ok()?.components() {
        at.push(part);
        if !is_dir(&at) {
            return None;
        }
    }
    metadata(path).filter(Metadata::is_file)?;
    let file = File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    Some((file, meta))
}

/// 中のどこにもリンクが無いフォルダか。見ている間に消えたものは数えない。
pub fn has_no_links(dir: &Path) -> bool {
    if !is_dir(dir) {
        return false;
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => return e.kind() == ErrorKind::NotFound,
    };
    entries.into_iter().all(|entry| {
        let kind = entry.and_then(|entry| Ok((entry.file_type()?, entry.path())));
        match kind {
            Ok((kind, path)) if kind.is_dir() => has_no_links(&path) || is_absent(&path),
            Ok((kind, _)) => kind.is_file(),
            Err(e) => e.kind() == ErrorKind::NotFound,
        }
    })
}

/// 途中と終わりのリンクをすべてたどった先。使う人が場所を決めたフォルダのためのもの。別のドライブに置く人や、リンクを置く
/// パッケージ管理がある。
///
/// 1 つずつ、触る前に行き先を確かめる。どれかがネットワークの上なら `None`。OS に任せると、途中のリンクも黙ってたどり、
/// 確かめる前に触ってしまう。
pub fn followed(path: &Path) -> Option<PathBuf> {
    followed_by(path, |at| {
        let is_link = metadata(at)?.is_symlink();
        Some(if is_link { Found::Link(fs::read_link(at).ok()?) } else { Found::Itself })
    })
}

/// パスの途中にあったもの。
pub enum Found {
    /// ファイルかフォルダ。
    Itself,
    /// ここへのリンク。
    Link(PathBuf),
}

/// `look` で 1 つずつ見ながら、`path` をたどる。`look` は、何も無ければ `None` を返す。
pub fn followed_by(path: &Path, mut look: impl FnMut(&Path) -> Option<Found>) -> Option<PathBuf> {
    if is_network(path) {
        return None;
    }
    let steps =
        |path: &Path| path.components().rev().map(|c| PathBuf::from(c.as_os_str())).collect::<Vec<_>>();
    let (mut at, mut rest, mut links) = (PathBuf::new(), steps(path), 0);
    while let Some(step) = rest.pop() {
        match step.components().next() {
            Some(Component::Normal(_)) => {}
            // たどった後なので、上のフォルダは 1 つ戻った所
            Some(Component::ParentDir) => {
                at.pop();
                continue;
            }
            Some(Component::CurDir) | None => continue,
            // ドライブか根
            Some(_) => {
                at.push(step);
                continue;
            }
        }
        let next = at.join(step);
        match look(&next)? {
            Found::Itself => at = next,
            Found::Link(to) => {
                links += 1;
                if links > MAX_LINKS || is_network(&to) {
                    return None;
                }
                rest.extend(steps(&to));
            }
        }
    }
    Some(at)
}

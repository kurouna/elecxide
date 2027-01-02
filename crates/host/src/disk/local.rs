//! 使う人が選んでいないものを、自分から見に行くときの入口。
//!
//! ネットワークの上には触らず、リンクはたどらない。Windows は触るだけで、相手に認証情報を送る。

use std::fs::{self, File, Metadata};
use std::io::{self, ErrorKind, Read};
use std::path::{Component, Path, PathBuf};

use constants::files::MAX_LINKS;
use editor::{is_network, is_same_ignoring_case};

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
    let file = File::open(path).ok().filter(|file| file.metadata().is_ok_and(|m| m.is_file()))?;
    String::from_utf8(read_within(file, limit).ok()??).ok()
}

/// 終わりまで読む。`limit` バイトより長ければ `None`。
///
/// 先に大きさを見ても、読むまでに伸びていることがある。大きさを限るなら、ここを通す。
pub fn read_within(from: impl Read, limit: u64) -> io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    from.take(limit.saturating_add(1)).read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= limit).then_some(bytes))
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
    let is_same = |(a, b): &(Component<'_>, Component<'_>)| {
        let [a_name, b_name] = [a, b].map(|part| part.as_os_str().to_string_lossy());
        a == b || platform::IGNORE_PATH_CASE && is_same_ignoring_case(&a_name, &b_name)
    };
    let known = path.components().zip(base.components()).take_while(is_same).count();
    // 知っている所は `base` の書き方で進む。大文字と小文字を区別するフォルダに、似た名前のリンクがあっても、そちらへは行かない
    let mut at: PathBuf = match known {
        0 => path.ancestors().last()?.to_owned(),
        _ => base.components().take(known).collect(),
    };
    let rest: Vec<_> = path.components().skip(at.components().count()).collect();
    let (name, dirs) = rest.split_last()?;
    for dir in dirs {
        at.push(dir);
        if !is_dir(&at) {
            return None;
        }
    }
    at.push(name);
    metadata(&at).filter(Metadata::is_file)?;
    let file = File::open(at).ok()?;
    let meta = file.metadata().ok().filter(Metadata::is_file)?;
    Some((file, meta))
}

/// 中のどこにもリンクが無いフォルダか。見ている間に消えたものは数えない。`stop` が真を返したら、確かめられなかったことにする。
///
/// 深さに限りが無いので、再帰にしない。深いフォルダを作られると、編集器ごと落ちる。
pub fn has_no_links(dir: &Path, stop: &dyn Fn() -> bool) -> bool {
    if !is_dir(dir) {
        return false;
    }
    let is_gone = |e: &io::Error| e.kind() == ErrorKind::NotFound;
    let mut folders = vec![dir.to_owned()];
    while let Some(dir) = folders.pop() {
        if stop() {
            return false;
        }
        // 見つけた後に、リンクに替わっていることがある
        if !is_dir(&dir) {
            if is_absent(&dir) {
                continue;
            }
            return false;
        }
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if is_gone(&e) => continue,
            Err(_) => return false,
        };
        for entry in entries {
            match entry.and_then(|entry| Ok((entry.file_type()?, entry))) {
                Ok((kind, entry)) if kind.is_dir() => folders.push(entry.path()),
                Ok((kind, _)) if kind.is_file() => {}
                Err(e) if is_gone(&e) => {}
                _ => return false,
            }
        }
    }
    true
}

/// 途中と終わりのリンクをすべてたどった先。使う人が場所を決めたフォルダのためのもの。別のドライブに置く人や、リンクを置く
/// パッケージ管理がある。
///
/// 1 つずつ、触る前に行き先を確かめる。どれかがネットワークの上なら `None`。OS に任せると、途中のリンクも黙ってたどり、
/// 確かめる前に触ってしまう。
pub fn followed(path: &Path) -> Option<PathBuf> {
    if let End::There(path) = end_of(path) { Some(path) } else { None }
}

/// `path` をたどった終わり。まだ無いものを作るときも、無いことを確かめる前に、途中のリンクを見る。
pub fn end_of(path: &Path) -> End {
    end_by(path, |at| {
        if is_network(at) {
            return Err(ErrorKind::PermissionDenied.into());
        }
        let is_link = fs::symlink_metadata(at)?.is_symlink();
        Ok(if is_link { Found::Link(fs::read_link(at)?) } else { Found::Itself })
    })
}

/// パスの途中にあったもの。
pub enum Found {
    /// ファイルかフォルダ。
    Itself,
    /// ここへのリンク。
    Link(PathBuf),
}

#[derive(Debug, PartialEq, Eq)]
pub enum End {
    /// ここにある。
    There(PathBuf),
    /// 無い。作るならここ。途中にリンクは無い。
    Missing(PathBuf),
    /// 使えない。ネットワークの上か、行き先の無いリンクか、見る権利が無い。
    Elsewhere,
}

/// `look` で 1 つずつ見ながら、絶対パス `path` をたどる。
pub fn end_by(path: &Path, mut look: impl FnMut(&Path) -> io::Result<Found>) -> End {
    if is_network(path) || !path.is_absolute() {
        return End::Elsewhere;
    }
    // OS が開くときと同じ形に直す。Windows は、リンクをたどる前に `..` を畳む。ディスクには触らない
    let Ok(path) = std::path::absolute(path) else { return End::Elsewhere };
    if is_network(&path) {
        return End::Elsewhere;
    }
    let steps =
        |path: &Path| path.components().rev().map(|c| PathBuf::from(c.as_os_str())).collect::<Vec<_>>();
    let (mut at, mut rest, mut links) = (PathBuf::new(), steps(&path), 0);
    // リンクの後に残っていた段の数。これより多く残っていれば、リンクの先の途中にいる
    let mut after_link = usize::MAX;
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
        match look(&next) {
            Ok(Found::Itself) => at = next,
            Ok(Found::Link(to)) => {
                links += 1;
                // `C:a` は、そのドライブで今いるフォルダから数えられ、行き先が決まらない
                let is_vague = !to.has_root() && matches!(to.components().next(), Some(Component::Prefix(_)));
                if links > MAX_LINKS || is_network(&to) || is_vague {
                    return End::Elsewhere;
                }
                after_link = after_link.min(rest.len());
                rest.extend(steps(&to));
            }
            Err(e)
                if e.kind() == ErrorKind::NotFound
                    && rest.len() < after_link
                    // 無いものの上へ戻ると、まだ見ていない所へ出る
                    && !rest.iter().any(|step| step.as_os_str() == "..") =>
            {
                rest.push(next);
                return End::Missing(at.join(rest.into_iter().rev().collect::<PathBuf>()));
            }
            Err(_) => return End::Elsewhere,
        }
    }
    End::There(at)
}

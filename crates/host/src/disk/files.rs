//! 開く、保存する、一覧する。

use std::ffi::OsStr;
use std::fs::{self, File, Metadata};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use constants::APP_NAME;
use editor::{
    DirEntry, FileStamp, FileState, LoadedFile, OpenError, Renamed, SaveError, SaveGuard, SaveRequest,
    SavedFile, is_same_ignoring_case,
};
use text::LineEnding;

use crate::codec;

fn stamp(meta: &Metadata) -> FileStamp {
    FileStamp { modified: meta.modified().ok(), len: meta.len() }
}

/// 今の様子。読む権利が無いなど、分からないこともある。
pub fn state(path: &Path) -> FileState {
    match fs::metadata(path) {
        Ok(meta) if meta.is_dir() => FileState::Folder,
        Ok(meta) => FileState::Present(stamp(&meta)),
        Err(e) if e.kind() == ErrorKind::NotFound => FileState::Missing,
        Err(_) => FileState::Unknown,
    }
}

pub fn load(path: &Path) -> Result<LoadedFile, OpenError> {
    let failed = |e: io::Error| match e.kind() {
        ErrorKind::NotFound => OpenError::NotFound,
        _ => OpenError::Other(e.to_string()),
    };
    // 読む前の状態を覚える。読んでいる間に書き換えられたら、次の保存で気付ける
    let meta = fs::metadata(path).map_err(failed)?;
    if meta.is_dir() {
        return Err(OpenError::IsDirectory);
    }
    if !meta.is_file() {
        // 端末や、ほかのプログラムへつながる口。読み終わりが来ないことがある
        return Err(OpenError::Other("It is not an ordinary file".into()));
    }
    let decoded = codec::decode(fs::read(path).map_err(failed)?);
    Ok(LoadedFile {
        content: decoded.content,
        encoding: decoded.encoding,
        stamp: stamp(&meta),
        lossy: decoded.lossy,
        read_only: platform::is_read_only(path, &meta),
    })
}

/// 途中で落ちても、前の内容か新しい内容のどちらかが必ず残る。
pub fn save(request: &SaveRequest) -> Result<SavedFile, SaveError> {
    put(&request.path, request.guard, || {
        let chunks = with_line_ending(request.text.chunks(0..request.text.len()), request.line_ending);
        codec::encode(chunks, &request.encoding).map_err(SaveError::Unencodable)
    })
}

/// `path` の今の様子。書いてよいと言われたものでなければ `Conflict`。
pub fn check(path: &Path, guard: SaveGuard) -> Result<Option<Metadata>, SaveError> {
    let now = match fs::metadata(path) {
        Ok(meta) if meta.is_dir() => return Err(SaveError::Other("it is a folder".into())),
        Ok(meta) => Some(meta),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(SaveError::Other(e.to_string())),
    };
    let expected = match guard {
        SaveGuard::Unchanged(seen) => now.as_ref().is_none_or(|m| stamp(m) == seen),
        SaveGuard::Absent => now.is_none(),
        SaveGuard::Overwrite => true,
    };
    if expected { Ok(now) } else { Err(SaveError::Conflict) }
}

/// 書いてよければ、`make` の作るものを書く。
pub fn put(
    path: &Path,
    guard: SaveGuard,
    make: impl FnOnce() -> Result<Vec<u8>, SaveError>,
) -> Result<SavedFile, SaveError> {
    let now = check(path, guard)?;
    let bytes = make()?;
    let mut is_late = false;
    let put = |new: &Path, target: &Path| {
        // 書いている間にも、置き換えを待つ間にも、ほかのプログラムが書くかもしれない
        let mut ready = || {
            is_late = matches!(check(path, guard), Err(SaveError::Conflict));
            if is_late { Err(ErrorKind::AlreadyExists.into()) } else { Ok(()) }
        };
        if now.is_some() {
            return platform::replace_file(new, target, ready);
        }
        platform::patiently(|| {
            ready()?;
            fs::rename(new, target)
        })
    };
    match replace(path, &bytes, now.as_ref(), put) {
        Ok(meta) => Ok(SavedFile { stamp: stamp(&meta) }),
        Err(_) if is_late => Err(SaveError::Conflict),
        Err(e) => Err(SaveError::Other(e.to_string())),
    }
}

/// 改行を置き換えながら流す。
fn with_line_ending<'a>(
    chunks: impl Iterator<Item = &'a str>,
    ending: LineEnding,
) -> impl Iterator<Item = &'a str> {
    let ending = ending.as_str();
    chunks.flat_map(move |chunk| {
        let whole = (ending == "\n").then_some(chunk);
        let lines = (ending != "\n").then(|| {
            chunk.split_inclusive('\n').flat_map(move |line| match line.strip_suffix('\n') {
                Some(body) => [body, ending],
                None => [line, ""],
            })
        });
        whole.into_iter().chain(lines.into_iter().flatten())
    })
}

/// リンクなら、リンクを残して先のファイルを書き換える。
fn follow_link(path: &Path) -> io::Result<PathBuf> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => fs::canonicalize(path),
        _ => Ok(path.to_owned()),
    }
}

/// `target` と同じフォルダの、まだ無い一時ファイル。書いている間のものとも、前に残ったものとも重ならない。
///
/// 名前に元の名前を入れると、いちばん長い名前のファイルを書けなくなる。
fn temporary_beside(target: &Path) -> io::Result<(PathBuf, File)> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    loop {
        let n = NEXT.fetch_add(1, Relaxed);
        let path = target.with_file_name(format!(".{APP_NAME}-{}-{n}.tmp", std::process::id()));
        match File::create_new(&path) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            made => return made.map(|file| (path, file)),
        }
    }
}

/// 同じフォルダの一時ファイルに書き、ディスクに届いてから置き換える。
///
/// 替えるのは `put`。利用者のファイルなら、付いている印も残すもの (`platform::replace_file`) を渡す。`path` がリンクなら、
/// リンクは残し、先のファイルを替える。設定を別の所で管理している人がいる。
pub fn replace(
    path: &Path,
    bytes: &[u8],
    old: Option<&Metadata>,
    put: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<Metadata> {
    if old.is_some_and(|old| platform::is_read_only(path, old)) {
        return Err(io::Error::new(ErrorKind::PermissionDenied, "the file is read-only"));
    }
    if path.file_name().is_none() {
        return Err(ErrorKind::InvalidInput.into());
    }
    let target = &follow_link(path)?;
    let (temporary, mut file) = temporary_beside(target)?;
    let mut is_put = false;
    let written = (|| {
        // 書いた後にすると、自分だけのものにしてあった中身を、その間ほかの人が読める
        if let Some(old) = old {
            file.set_permissions(old.permissions())?;
        }
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        // 置き換えた後に見ると、その間にほかが書いたものを、自分の書いたものと取り違える
        let written = fs::metadata(&temporary)?;
        is_put = true;
        put(&temporary, target)?;
        // 引き継ぐものがあると、OS が書いた日時を進める。中身が自分のものなら、それが今の様子
        let now = fs::metadata(target).ok().filter(|now| stamp(now) != stamp(&written));
        Ok(now.filter(|_| fs::read(target).is_ok_and(|now| now == bytes)).unwrap_or(written))
    })();
    let Err(e) = &written else { return written };
    if is_put && old.is_some() && fs::symlink_metadata(target).is_err_and(|e| e.kind() == ErrorKind::NotFound)
    {
        // 置き換えの途中で元のファイルが無くなった。一時ファイルが、残っている唯一の写し
        return Err(io::Error::new(e.kind(), format!("{e}; the text is in {}", temporary.display())));
    }
    let _ = platform::patiently(|| fs::remove_file(&temporary));
    written
}

/// 空のファイルかフォルダを作る。途中のフォルダも作る。
pub fn create(path: &Path, is_dir: bool) -> Result<PathBuf, String> {
    let made = (|| {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        if is_dir { fs::create_dir(path) } else { File::create_new(path).map(|_| ()) }
    })();
    match made {
        Ok(()) => Ok(path.to_owned()),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            Err(format!("File already exists: {}", path.display()))
        }
        Err(e) => Err(format!("Cannot create {}: {e}", path.display())),
    }
}

/// 同じフォルダの同じものの、大文字と小文字だけが違う名前か。
///
/// たどった先では比べない。`from` がリンクだと、`to` という別のものと同じに見える。
fn is_another_spelling(from: &Path, to: &Path) -> bool {
    let name = |path: &Path| path.file_name().map(|name| name.to_string_lossy().into_owned());
    let (Some(old), Some(new)) = (from.parent(), to.parent()) else { return false };
    // 確かめられないことは、同じだとはみなさない。同じとみなすと、`to` にあるものを上書きする
    let is_same = || fs::canonicalize(old).is_ok_and(|old| fs::canonicalize(new).is_ok_and(|new| old == new));
    // 大文字と小文字を区別する所では、`to` という名前のものが別にありうる
    name(from).zip(name(to)).is_some_and(|(from, to)| is_same_ignoring_case(&from, &to))
        && (old == new || is_same())
        && lacks(new, to.file_name())
}

/// フォルダに、その書き方の名前が無いことが、確かめられたか。
fn lacks(dir: &Path, name: Option<&OsStr>) -> bool {
    fs::read_dir(dir)
        .is_ok_and(|mut names| names.all(|entry| entry.is_ok_and(|entry| Some(&*entry.file_name()) != name)))
}

/// 名前を変える。行き先に別のファイルがあれば断る。
pub fn rename(from: &Path, to: &Path) -> Result<Renamed, String> {
    let mut to = to.to_owned();
    let moved = fs::symlink_metadata(from).is_ok();
    let respells = moved && is_another_spelling(from, &to);
    if !respells
        && to.is_dir()
        && let Some(name) = from.file_name()
    {
        to.push(name);
    }
    if !respells && fs::symlink_metadata(&to).is_ok() {
        return Err(format!("File already exists: {}", to.display()));
    }
    if moved {
        platform::rename(from, &to).map_err(|e| format!("Cannot rename: {e}"))?;
    }
    Ok(Renamed { path: to, moved })
}

/// フォルダの中身。読めなければ空。
pub fn list(dir: &Path) -> Vec<DirEntry> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut entries: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let kind = entry.file_type().ok()?;
            let is_dir = kind.is_dir() || platform::is_dir_link(kind, &entry.path());
            Some(DirEntry { name: entry.file_name().into_string().ok()?, is_dir })
        })
        .collect();
    entries.sort_by_cached_key(|e| (!e.is_dir, e.name.to_lowercase()));
    entries
}

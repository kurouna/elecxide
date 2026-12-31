//! 2 つのフォルダの、すべてのファイルを比べる。
//!
//! リンクはたどらない。保管庫と、取り寄せた部品のフォルダは見ない。

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use constants::compare::{MAX_FOLDER_FILES, READ_BYTES};
use constants::search::SKIPPED_DIRS;
use editor::{FolderComparison, Likeness};

use crate::process::control::Control;

/// 片側のフォルダの中身。名前は `/` 区切り。
#[derive(Default)]
pub struct Listing {
    /// ファイルと、その大きさ。読めなかったフォルダやファイルは `None`。
    pub found: BTreeMap<String, Option<u64>>,
    /// あるが、中を見られなかったものと、たどらなかったリンク。空の名前は、いちばん上のフォルダ。
    pub closed: BTreeSet<String>,
    /// 上限で、途中でやめた。
    pub is_cut: bool,
}

/// いちばん上のフォルダを、読めなかったものとして見せる名前。
const TOP: &str = "./";

impl Listing {
    /// 見つからなかった `name` が、見られなかった所にあるかもしれないか。
    pub fn may_hide(&self, name: &str) -> bool {
        let is_closed = |path: &str| self.closed.contains(path);
        let mut dirs = name.match_indices('/').map(|(at, _)| &name[..at]);
        self.is_cut || is_closed("") || is_closed(name) || dirs.any(is_closed)
    }

    /// 読み切れなかったフォルダ。`prefix` は、`/` で終わるか、空。
    fn close(&mut self, prefix: String) {
        self.closed.insert(prefix.trim_end_matches('/').to_owned());
        self.found.insert(if prefix.is_empty() { TOP.to_owned() } else { prefix }, None);
    }
}

pub fn compare(old: &Path, new: &Path, control: &Control) -> Result<FolderComparison, String> {
    let [a, b] =
        [old, new].map(|dir| list(dir, control).map_err(|e| format!("Cannot read {}: {e}", dir.display())));
    let (a, b) = (a?, b?);
    let mut found = FolderComparison { files: Vec::new(), is_cut: a.is_cut || b.is_cut };
    let names: BTreeSet<_> = a.found.keys().chain(b.found.keys()).collect();
    for name in names {
        if control.is_stopped() {
            break;
        }
        let likeness = match (a.found.get(name), b.found.get(name)) {
            (Some(Some(x)), Some(Some(y))) if x != y => Likeness::Differs,
            (Some(Some(_)), Some(Some(_))) => match is_same(&old.join(name), &new.join(name), control) {
                Ok(true) => Likeness::Same,
                Ok(false) => Likeness::Differs,
                Err(_) => Likeness::Unknown,
            },
            (Some(None), _) | (_, Some(None)) => Likeness::Unknown,
            (None, _) if a.may_hide(name) => Likeness::Unknown,
            (_, None) if b.may_hide(name) => Likeness::Unknown,
            (Some(_), None) => Likeness::OnlyOld,
            (None, _) => Likeness::OnlyNew,
        };
        found.files.push((name.clone(), likeness));
    }
    Ok(found)
}

fn list(root: &Path, control: &Control) -> io::Result<Listing> {
    let mut files = Listing::default();
    let mut waiting: Vec<(PathBuf, String)> = vec![(root.to_owned(), String::new())];
    while let Some((dir, prefix)) = waiting.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if prefix.is_empty() => return Err(e),
            Err(_) => {
                files.close(prefix);
                continue;
            }
        };
        for entry in entries {
            if control.is_stopped() {
                return Ok(files);
            }
            let Ok(entry) = entry else {
                // 続きは分からない。黙って飛ばすと、片方にしか無いことになる
                files.close(prefix.clone());
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = format!("{prefix}{name}");
            let Ok(kind) = entry.file_type() else {
                // ファイルかフォルダかも分からない
                files.closed.insert(path.clone());
                files.found.insert(path, None);
                continue;
            };
            if kind.is_dir() {
                if SKIPPED_DIRS.contains(&name.as_str()) {
                    files.closed.insert(path);
                } else {
                    waiting.push((entry.path(), path + "/"));
                }
            } else if kind.is_file() {
                if files.found.len() == MAX_FOLDER_FILES {
                    files.is_cut = true;
                    return Ok(files);
                }
                files.found.insert(path, entry.metadata().ok().map(|m| m.len()));
            } else {
                files.closed.insert(path);
            }
        }
    }
    Ok(files)
}

/// 中身のバイト列が同じか。止められたら、違うものとする。
fn is_same(a: &Path, b: &Path, control: &Control) -> io::Result<bool> {
    let [mut a, mut b] = [File::open(a)?, File::open(b)?];
    let [mut x, mut y] = [[0; READ_BYTES]; 2];
    while !control.is_stopped() {
        let n = fill(&mut a, &mut x)?;
        if n != fill(&mut b, &mut y)? || x[..n] != y[..n] {
            return Ok(false);
        }
        if n == 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 終わりに着くまで、いっぱいに読む。
fn fill(from: &mut impl Read, into: &mut [u8]) -> io::Result<usize> {
    let mut len = 0;
    while len < into.len() {
        match from.read(&mut into[len..])? {
            0 => break,
            n => len += n,
        }
    }
    Ok(len)
}

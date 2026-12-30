//! elecdex のファイルを見る。書く口は無い。

use std::fs;
use std::path::{Path, PathBuf};

use constants::translate::SETTINGS_BYTES;
use plamo::elecdex::Files;

use crate::local;

pub(super) struct Disk;

impl Files for Disk {
    fn is_dir(&self, path: &Path) -> bool {
        followed(path).is_some_and(|path| local::is_dir(&path))
    }

    fn read(&self, path: &Path) -> Option<String> {
        local::read(&followed(path)?, SETTINGS_BYTES)
    }

    fn list(&self, dir: &Path) -> Vec<String> {
        let Some(dir) = followed(dir).filter(|dir| local::is_dir(dir)) else { return Vec::new() };
        let entries = fs::read_dir(dir).into_iter().flatten().flatten();
        entries.filter_map(|entry| entry.file_name().into_string().ok()).collect()
    }

    fn size(&self, path: &Path) -> Option<u64> {
        local::metadata(&followed(path)?).filter(|m| m.is_file()).map(|m| m.len())
    }
}

/// リンクなら、その先。大きいモデルを別のドライブに置く人や、リンクを置くパッケージ管理がある。
///
/// 先がネットワークの上なら、`local` が断る。リンクの先のリンクまでは、たどらない。
fn followed(path: &Path) -> Option<PathBuf> {
    if !local::metadata(path)?.is_symlink() {
        return Some(path.to_owned());
    }
    Some(path.parent()?.join(fs::read_link(path).ok()?))
}

//! elecdex のファイルを見る。書く口は無い。

use std::fs;
use std::path::Path;

use constants::translate::SETTINGS_BYTES;
use plamo::elecdex::Files;

use crate::local;

pub(super) struct Disk;

impl Files for Disk {
    fn is_dir(&self, path: &Path) -> bool {
        local::followed(path).is_some_and(|path| local::is_dir(&path))
    }

    fn read(&self, path: &Path) -> Option<String> {
        local::read(&local::followed(path)?, SETTINGS_BYTES)
    }

    fn list(&self, dir: &Path) -> Vec<String> {
        let Some(dir) = local::followed(dir).filter(|dir| local::is_dir(dir)) else { return Vec::new() };
        let entries = fs::read_dir(dir).into_iter().flatten().flatten();
        entries.filter_map(|entry| entry.file_name().into_string().ok()).collect()
    }

    fn size(&self, path: &Path) -> Option<u64> {
        local::metadata(&local::followed(path)?).filter(|m| m.is_file()).map(|m| m.len())
    }
}

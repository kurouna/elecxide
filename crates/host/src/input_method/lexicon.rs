//! Mozc のユーザー辞書のファイル。

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use constants::lexicon::{MAX_FILE_BYTES, MAX_IMPORT_BYTES};
use lexicon::{Answer, Order, Storage};

use crate::disk::files;
use crate::input_method::mozc::check_profile;

const FILE: &str = "user_dictionary.db";
/// 書き換える前の中身を、1 つだけ残す。
const BACKUP: &str = "user_dictionary.db.bak";

/// `profile` の辞書に、頼まれたことをする。読めない辞書には書き込まない。
pub fn run(profile: &Path, order: Order) -> Result<Answer, String> {
    // 読んで書く間に、ほかの頼みを割り込ませない
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);

    let path = profile.join(FILE);
    let failed = |e: std::io::Error| format!("Cannot use {}: {e}", path.display());
    check_profile(profile).map_err(failed)?;
    // 辞書でないものを読み込んで、メモリを使い切らない
    let old = match fs::metadata(&path) {
        Ok(meta) if !meta.is_file() => return Err(failed(ErrorKind::InvalidData.into())),
        Ok(meta) if meta.len() > MAX_FILE_BYTES => return Err(format!("{} is too large", path.display())),
        Ok(_) => Some(fs::read(&path).map_err(failed)?),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(failed(e)),
    };
    let mut storage = Storage::read(old.as_deref().unwrap_or_default()).map_err(|e| e.to_string())?;
    let done = storage.carry_out(order, read_import)?;
    if done.is_change() {
        fs::create_dir_all(profile).map_err(failed)?;
        if let Some(old) = &old {
            files::replace(&profile.join(BACKUP), old, None, platform::rename).map_err(failed)?;
        }
        let meta = old.is_some().then(|| fs::metadata(&path)).transpose().map_err(failed)?;
        files::replace(&path, &storage.write(), meta.as_ref(), platform::rename).map_err(failed)?;
    }
    Ok(Answer { done, entries: storage.entries().map_err(|e| e.to_string())? })
}

fn read_import(path: PathBuf) -> Result<String, String> {
    let shown = path.display();
    let len = fs::metadata(&path).map_err(|e| format!("Cannot open {shown}: {e}"))?.len();
    if len > MAX_IMPORT_BYTES {
        return Err(format!("{shown} is too large to import"));
    }
    files::load(&path).map(|file| file.content).map_err(|e| match e {
        editor::OpenError::NotFound => format!("File not found: {shown}"),
        editor::OpenError::IsDirectory => format!("{shown} is a directory"),
        editor::OpenError::Other(why) => format!("Cannot open {shown}: {why}"),
    })
}

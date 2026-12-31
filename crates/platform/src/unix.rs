//! macOS と Linux で同じもの。

use std::fs::{self, FileType};
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, chown};
use std::path::Path;

use raw_window_handle::HasWindowHandle;

use crate::Area;

pub const HOME_VARIABLE: &str = "HOME";
pub const LINE_ENDING: &str = "\n";
/// 見張っているフォルダの、上のフォルダの名前を変えられないか。
pub const WATCH_BLOCKS_RENAME: bool = false;

/// 書いたとおりの名前として読まれるか。
pub fn is_literal(_name: &str) -> bool {
    true
}

pub fn is_dir_link(file_type: FileType, path: &Path) -> bool {
    file_type.is_symlink() && path.is_dir()
}

pub(crate) fn replace_file(new: &Path, target: &Path) -> io::Result<()> {
    let (old, made) = (fs::metadata(target)?, fs::metadata(new)?);
    if (old.uid(), old.gid()) != (made.uid(), made.gid()) {
        // 権利が無ければ、自分のものになる。持ち主を変えると、実行の印が落ちることがある
        let _ = chown(new, Some(old.uid()), Some(old.gid()));
        fs::set_permissions(new, old.permissions())?;
    }
    fs::rename(new, target)
}

pub fn is_minimized(_window: &impl HasWindowHandle) -> bool {
    false
}

pub fn request_redraw(_window: &impl HasWindowHandle) {}

pub fn set_composition_area(_window: &impl HasWindowHandle, _area: Area) {}

pub fn toggle_ime(_window: &impl HasWindowHandle) {}

pub fn ime_writes_japanese(_window: &impl HasWindowHandle) -> Option<bool> {
    None
}

pub fn on_ime_change(_window: &impl HasWindowHandle, _notify: impl Fn() + 'static) {}

pub fn color_title_bar(_window: &impl HasWindowHandle, _background: [u8; 3], _text: [u8; 3], _dark: bool) {}

/// まだ調べられないので、いつも真。
pub fn is_heard_only_by(_port: u16, _id: u32) -> bool {
    true
}

pub(crate) fn fill_random(bytes: &mut [u8]) -> io::Result<()> {
    fs::File::open("/dev/urandom")?.read_exact(bytes)
}

//! macOS と Linux で同じもの。

use std::fs::FileType;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};

use raw_window_handle::HasWindowHandle;

use crate::Area;

pub const HOME_VARIABLE: &str = "HOME";
pub const LINE_ENDING: &str = "\n";
/// 見張っているフォルダの、上のフォルダの名前を変えられないか。
pub const WATCH_BLOCKS_RENAME: bool = false;

/// 子プロセスと、それが起こしたものすべて。手放しても、動いているものは終わらない。
pub struct Tree;

impl Tree {
    pub fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        // 子の番号が、組の番号になる
        Ok((command.process_group(0).spawn()?, Self))
    }

    pub fn kill(&self, child: &mut Child) {
        let group = format!("-{}", child.id());
        // もう終わっていれば、することが無い
        let _ = Command::new("kill").args(["-KILL", "--", &group]).status();
        let _ = child.kill();
    }
}

pub fn hide_console(_command: &mut Command) {}

pub fn is_dir_link(file_type: FileType, path: &Path) -> bool {
    file_type.is_symlink() && path.is_dir()
}

pub fn request_redraw(_window: &impl HasWindowHandle) {}

pub fn set_composition_area(_window: &impl HasWindowHandle, _area: Area) {}

pub fn toggle_ime(_window: &impl HasWindowHandle) {}

pub fn ime_writes_japanese(_window: &impl HasWindowHandle) -> Option<bool> {
    None
}

pub fn on_ime_change(_window: &impl HasWindowHandle, _notify: impl Fn() + 'static) {}

pub fn color_title_bar(_window: &impl HasWindowHandle, _background: [u8; 3], _text: [u8; 3], _dark: bool) {}

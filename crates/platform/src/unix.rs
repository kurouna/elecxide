//! macOS と Linux で同じもの。

use std::ffi::{CString, c_char, c_int, c_long};
use std::fs::{self, FileType};
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, chown};
use std::path::{Path, PathBuf};
use std::time::Duration;

use raw_window_handle::HasWindowHandle;

use crate::{Area, TrayEvent, TrayText};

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

/// 開いているファイルも、替えたり消したりできる。
pub(crate) fn is_busy(_error: &io::Error) -> bool {
    false
}

/// OS が書かせてくれるか。分からなければ、書いてみるまでは書けるものとする。
pub(crate) fn may_write(path: &Path) -> bool {
    const W_OK: c_int = 2;
    let Ok(name) = CString::new(path.as_os_str().as_bytes()) else { return true };
    // SAFETY: 名前は NUL で終わり、呼び出しの間生きている。
    let done = unsafe { access(name.as_ptr(), W_OK) };
    let is_refusal = |e: io::Error| {
        matches!(e.kind(), io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem)
    };
    done == 0 || !is_refusal(io::Error::last_os_error())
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

/// 書き出したもの (`platform::alarm`) が端末に見える。
pub(crate) fn alarm(_message: &str) {}

pub(crate) fn create_private_dir(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new().mode(0o700).create(path)
}

pub fn is_minimized(_window: &impl HasWindowHandle) -> bool {
    false
}

pub fn attract(_window: &impl HasWindowHandle) {}

pub fn request_redraw(_window: &impl HasWindowHandle) {}

/// 変換中の文字を捨てさせる方法は無い。
pub fn drop_composition(_window: &impl HasWindowHandle) {}

pub fn set_composition_area(_window: &impl HasWindowHandle, _area: Area) {}

/// 始めるフォルダを渡せる画面は無い。
pub fn file_picker(
    _window: &impl HasWindowHandle,
    _dir: &Path,
    _answer: impl FnOnce(io::Result<Option<PathBuf>>) + Send + 'static,
) -> bool {
    false
}

/// 頼む方法は無い。
pub fn toggle_ime(_window: &impl HasWindowHandle) -> bool {
    false
}

pub fn ime_writes_japanese(_window: &impl HasWindowHandle) -> Option<bool> {
    None
}

pub fn on_ime_change(_window: &impl HasWindowHandle, _notify: impl Fn() + 'static) {}

pub fn color_title_bar(_window: &impl HasWindowHandle, _background: [u8; 3], _text: [u8; 3], _dark: bool) {}

/// 通知領域に置くアイコンは無い。
pub const HAS_TRAY: bool = false;

#[derive(Debug)]
pub struct Tray;

impl Tray {
    pub fn new(
        _window: &impl HasWindowHandle,
        _text: TrayText,
        _config: &Path,
        _notify: impl Fn(TrayEvent) + 'static,
    ) -> Option<Self> {
        None
    }

    pub fn is_shown(&self) -> bool {
        false
    }

    pub fn hide_window(&self) {}

    pub fn tell(&self, _title: &str, _message: &str) {}
}

pub fn summon(_config: &Path) -> bool {
    false
}

pub fn hold_shutdown(_window: &impl HasWindowHandle, _reason: Option<&str>) {}

pub(crate) fn fill_random(bytes: &mut [u8]) -> io::Result<()> {
    fs::File::open("/dev/urandom")?.read_exact(bytes)
}

/// `clock_gettime` が書く形。
#[repr(C)]
struct Timespec {
    seconds: c_long,
    nanos: c_long,
}

unsafe extern "C" {
    fn access(path: *const c_char, mode: c_int) -> c_int;
    fn clock_gettime(clock: c_int, to: *mut Timespec) -> c_int;
}

pub(crate) fn thread_time() -> Option<Duration> {
    // CLOCK_THREAD_CPUTIME_ID。番号は OS ごとに違うので、知らない OS では測らない
    let clock = match std::env::consts::OS {
        "linux" => 3,
        "macos" => 16,
        _ => return None,
    };
    let mut now = Timespec { seconds: 0, nanos: 0 };
    // SAFETY: `now` は OS の書く形で、呼び出しの間生きている。
    if unsafe { clock_gettime(clock, &raw mut now) } != 0 {
        return None;
    }
    let nanos = Duration::from_nanos(u64::try_from(now.nanos).ok()?);
    Duration::from_secs(u64::try_from(now.seconds).ok()?).checked_add(nanos)
}

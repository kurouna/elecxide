//! ディスクとのやり取り。

mod codec;
mod files;
mod folders;
mod local;
mod search;
mod store;
mod watcher;

use std::path::Path;

/// 中身の一覧を見せないフォルダにする。戻すまでが `during`。
fn unlisted<R>(dir: &Path, during: impl FnOnce() -> R) -> R {
    #[cfg(windows)]
    let set = |is_open: bool| {
        // `S-1-1-0` は、すべての人
        let how: &[&str] = if is_open { &["/remove:d", "*S-1-1-0"] } else { &["/deny", "*S-1-1-0:(RD)"] };
        let done = std::process::Command::new("icacls").arg(dir).args(how).output().expect("icacls");
        assert!(done.status.success(), "{done:?}");
    };
    #[cfg(unix)]
    let set = |is_open: bool| {
        use std::os::unix::fs::PermissionsExt;
        let mode = if is_open { 0o755 } else { 0o311 };
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).expect("permissions");
    };
    set(false);
    let result = during();
    set(true);
    result
}

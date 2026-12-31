//! ディスクとのやり取り。

mod codec;
mod files;
mod folders;
mod lexicon;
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
        // 落ちている途中にまた落ちると、わけを言わずに終わる
        assert!(done.status.success() || std::thread::panicking(), "{done:?}");
    };
    #[cfg(unix)]
    let set = |is_open: bool| {
        use std::os::unix::fs::PermissionsExt;
        let mode = if is_open { 0o755 } else { 0o311 };
        let done = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode));
        assert!(done.is_ok() || std::thread::panicking(), "{done:?}");
    };
    /// 途中で落ちても戻す。戻さないと、一時フォルダを消せない。
    struct Opened<F: Fn(bool)>(F);
    impl<F: Fn(bool)> Drop for Opened<F> {
        fn drop(&mut self) {
            (self.0)(true);
        }
    }
    let opened = Opened(set);
    (opened.0)(false);
    during()
}

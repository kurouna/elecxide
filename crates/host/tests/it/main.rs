mod arguments;
mod background;
mod clipboard;
mod disk;
mod figures;
mod input_method;
mod lookup;
mod placement;
mod plugins;
mod preview;
mod process;
mod repository;
mod session;
mod tasks;
mod translation;

use std::time::{Duration, Instant};

use host::process::control::Control;

/// 固まったことを見つけるためだけの待ち時間。通るときは、ここまで待たない。
///
/// ほかの試験と並ぶと、子プロセスは起きるだけで何十秒もかかることがある。速さを確かめるのには使わない。
const LIMIT: Duration = Duration::from_secs(120);
/// 止めなければ終わらないものが動く秒数。`LIMIT` より長いので、待っただけでは終わらない。
const ENDLESS: u32 = 300;

/// 起きるまで待つ。起きなければ、固まらずに試験を落とす。
#[track_caller]
fn wait_until(what: &str, mut is_so: impl FnMut() -> bool) {
    let limit = Instant::now() + LIMIT;
    while !is_so() {
        assert!(Instant::now() < limit, "{what} が起きない");
        std::thread::yield_now();
    }
}

/// 始まる前に止めた仕事に渡すもの。
fn stopped() -> Control {
    let control = Control::default();
    control.stop();
    control
}

/// リンクを作れたか。作れない PC では試験を飛ばすが、CI では、飛ばしたことに気付けないので落とす。
fn can_link(made: &std::io::Result<()>) -> bool {
    assert!(made.is_ok() || std::env::var_os("CI").is_none(), "{made:?}");
    if made.is_err() {
        eprintln!("skipped: links cannot be made here");
    }
    made.is_ok()
}

/// `at` を、ファイル `to` へのリンクにする。Windows は、開発者モードでなければ作らせないので、そのときは `false`。
fn link_file(at: &std::path::Path, to: &std::path::Path) -> bool {
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(to, at);
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(to, at);
    can_link(&made)
}

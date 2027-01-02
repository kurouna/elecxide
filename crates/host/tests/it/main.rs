mod agent_talk;
mod analyst;
mod arguments;
mod background;
mod bundled;
mod clipboard;
mod clock;
mod composing;
mod disk;
mod figures;
mod input_method;
mod paper;
mod placement;
mod plugins;
mod preview;
mod process;
mod repository;
mod session;
mod tasks;
mod translation;
mod waiting;

use std::path::{Path, PathBuf};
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

/// 本物の Mozc。`scripts/fetch-mozc.py` が置いたものを使い、無ければ飛ばす。`ELECXIDE_MOZC_HELPER` で、ほかの版に替えられる。
/// `ELECXIDE_REQUIRE_MOZC` があれば、飛ばさずに落ちる。リリースの前に、確かめないまま通さないため。
fn mozc_helper() -> Option<PathBuf> {
    let program = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/elecxide");
    let helper = std::env::var_os("ELECXIDE_MOZC_HELPER").map(PathBuf::from);
    let bundled = || {
        let mut helpers = host::bundled::helpers(&program).into_iter();
        helpers.find(|(method, _)| *method == settings::InputMethod::Mozc).map(|(_, path)| path)
    };
    let helper = helper.or_else(bundled);
    let is_needed = std::env::var_os("ELECXIDE_REQUIRE_MOZC").is_some();
    assert!(helper.is_some() || !is_needed, "Mozc が無い。`python scripts/fetch-mozc.py` で置く");
    if helper.is_none() {
        eprintln!("skipped: no Mozc here");
    }
    helper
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

/// 何も答えず、入力が閉じると終わるプログラム。
fn silent_program(dir: &std::path::Path, greeting: &str) -> std::path::PathBuf {
    if cfg!(windows) {
        let path = dir.join("silent.cmd");
        std::fs::write(&path, format!("@echo {greeting}\r\n@findstr elecxide-never >nul\r\n"))
            .expect("script");
        return path;
    }
    let path = dir.join("silent.sh");
    std::fs::write(&path, format!("#!/bin/sh\necho '{greeting}'\ncat >/dev/null\n")).expect("script");
    #[cfg(unix)]
    std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).expect("mode");
    path
}

/// フォルダを、ずっと前に書いたことにする。
fn make_old(dir: &std::path::Path) {
    let mut options = std::fs::File::options();
    #[cfg(windows)]
    {
        const BACKUP_SEMANTICS: u32 = 0x0200_0000;
        std::os::windows::fs::OpenOptionsExt::custom_flags(options.write(true), BACKUP_SEMANTICS);
    }
    #[cfg(unix)]
    options.read(true);
    let old = std::time::SystemTime::now() - constants::migemo::STALE * 2;
    options.open(dir).expect("open").set_modified(old).expect("time");
}

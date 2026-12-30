use std::fs;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

use host::watcher::Watcher;

const LIMIT: Duration = Duration::from_secs(10);
/// 何も届かないことを確かめる長さ。まとめる時間より長い。
const QUIET: Duration = Duration::from_millis(600);

fn start() -> (Watcher, Receiver<()>) {
    let (sender, told) = channel();
    (Watcher::start(move || sender.send(()).is_ok()), told)
}

#[test]
fn changes_in_a_folder_are_told_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (watcher, told) = start();
    watcher.watch(vec![dir.path().join("none"), dir.path().to_owned()]);
    // 見張り始めるのを待つ
    let file = dir.path().join("a.txt");
    while told.recv_timeout(Duration::from_millis(300)).is_err() {
        fs::write(&file, "x").expect("write");
    }
    while told.recv_timeout(QUIET).is_ok() {}
    for n in 0..5 {
        fs::write(&file, n.to_string()).expect("write");
    }
    assert_eq!(told.recv_timeout(LIMIT), Ok(()));
    assert_eq!(told.recv_timeout(QUIET), Err(RecvTimeoutError::Timeout), "1 度にまとめる");
    watcher.watch(Vec::new());
    std::thread::sleep(QUIET);
    while told.try_recv().is_ok() {}
    fs::write(&file, "y").expect("write");
    assert_eq!(told.recv_timeout(QUIET), Err(RecvTimeoutError::Timeout), "もう見張らない");
}

#[test]
fn watched_folders_can_still_be_renamed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (upper, lower, other) =
        (dir.path().join("a"), dir.path().join("a").join("b"), dir.path().join("a/b/c/d"));
    fs::create_dir_all(&other).expect("dir");
    let (watcher, told) = start();
    watcher.watch(vec![dir.path().to_owned(), upper.clone(), lower.clone()]);
    while told.recv_timeout(Duration::from_millis(300)).is_err() {
        fs::write(lower.join("x.txt"), "x").expect("write");
    }
    while told.recv_timeout(QUIET).is_ok() {}
    fs::write(other.join("x.txt"), "xy").expect("write");
    assert_eq!(told.recv_timeout(QUIET), Err(RecvTimeoutError::Timeout), "頼んでいないフォルダ");
    fs::rename(&upper, dir.path().join("renamed")).expect("rename");
    assert_eq!(told.recv_timeout(LIMIT), Ok(()));
}

use std::fs;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use constants::files::{WATCH_QUIET, WATCH_RETRY};
use host::watcher::{Watcher, changed_paths};

/// 何も届かないことを確かめる長さ。まとめる時間より長い。
const QUIET: Duration = Duration::from_millis(600);

fn start() -> (Watcher, Receiver<()>) {
    let (sender, told) = channel();
    (Watcher::start(move || sender.send(()).is_ok()), told)
}

/// 静まるまで読み捨てる。見張る直前にフォルダを作ったことを、後から知らせてくる OS がある (macOS)。
fn settle(told: &Receiver<()>) {
    while told.recv_timeout(QUIET).is_ok() {}
}

/// `act` が何も知らせないこと。混んだ macOS は、前のことを何秒も遅れて知らせるので、静かな回が 1 度あればよい。
/// `act` のせいで届くのなら、静かな回は無い。
fn tells_nothing(told: &Receiver<()>, act: impl Fn()) -> bool {
    (0..5).any(|_| {
        settle(told);
        act();
        told.recv_timeout(QUIET) == Err(RecvTimeoutError::Timeout)
    })
}

/// 読んでから見張り始めるまでに変わったものは、OS が知らせてこない。見張り始めたことを知らせ、見てもらう。
#[test]
fn a_new_watch_is_told_once() {
    let (dir, other) = (tempfile::tempdir().expect("temp dir"), tempfile::tempdir().expect("temp dir"));
    let (dir, other) = (dir.path().to_owned(), other.path().to_owned());
    let (watcher, told) = start();
    watcher.watch(vec![dir.clone()]);
    assert_eq!(told.recv_timeout(crate::LIMIT), Ok(()));
    assert!(tells_nothing(&told, || watcher.watch(vec![dir.clone()])), "もう見張っている");
    let is_quiet = (0..5).any(|_| {
        watcher.watch(vec![dir.clone(), other.clone()]);
        assert_eq!(told.recv_timeout(crate::LIMIT), Ok(()));
        settle(&told);
        watcher.watch(vec![dir.clone()]);
        told.recv_timeout(QUIET) == Err(RecvTimeoutError::Timeout)
    });
    assert!(is_quiet, "減らしただけ");
}

#[test]
fn changes_in_a_folder_are_told_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (watcher, told) = start();
    watcher.watch(vec![dir.path().join("none"), dir.path().to_owned()]);
    let file = dir.path().join("a.txt");
    assert_eq!(told.recv_timeout(crate::LIMIT), Ok(()), "見張り始め");
    // 書く間が空いた回は、まとまらないのが正しい。混んだ機械では起きるので、まとまるまでやり直す
    let is_once = (0..20).any(|_| {
        settle(&told);
        let start = Instant::now();
        for n in 0..5 {
            fs::write(&file, n.to_string()).expect("write");
        }
        let is_quick = start.elapsed() < WATCH_QUIET / 2;
        assert_eq!(told.recv_timeout(crate::LIMIT), Ok(()));
        is_quick && told.recv_timeout(QUIET) == Err(RecvTimeoutError::Timeout)
    });
    assert!(is_once, "1 度にまとめる");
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
    assert_eq!(told.recv_timeout(crate::LIMIT), Ok(()), "見張り始め");
    settle(&told);
    let write = || fs::write(other.join("x.txt"), "xy").expect("write");
    assert!(tells_nothing(&told, write), "頼んでいないフォルダ");
    fs::rename(&upper, dir.path().join("renamed")).expect("rename");
    assert_eq!(told.recv_timeout(crate::LIMIT), Ok(()));
}

/// `git checkout` は、フォルダを消して作り直すことがある。まだ無かったフォルダも、できれば見張る。
#[test]
fn a_folder_made_again_is_watched_again() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (inner, late) = (dir.path().join("inner"), dir.path().join("late"));
    fs::create_dir(&inner).expect("dir");
    let (watcher, told) = start();
    watcher.watch(vec![inner.clone(), late.clone()]);
    assert_eq!(told.recv_timeout(crate::LIMIT), Ok(()), "見張り始め");
    settle(&told);
    fs::remove_dir(&inner).expect("remove");
    // 消えかけの名前では、しばらく作れない
    platform::patiently(|| fs::create_dir(&inner)).expect("made again");
    fs::create_dir(&late).expect("dir");
    for dir in [inner, late] {
        // 見張り直せたかは外から見えないので、届くまで書く
        let start = Instant::now();
        for n in 0.. {
            while told.recv_timeout(WATCH_RETRY * 2).is_ok() {}
            fs::write(dir.join("a.txt"), n.to_string()).expect("write");
            if told.recv_timeout(WATCH_RETRY).is_ok() {
                break;
            }
            assert!(start.elapsed() < crate::LIMIT, "{}", dir.display());
        }
    }
}

#[test]
fn letting_go_ends_the_watch() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (watcher, told) = start();
    watcher.watch(vec![dir.path().to_owned()]);
    drop(watcher);
    // 見張り始めの知らせは、間に合うことも、間に合わないこともある
    let end = std::iter::repeat_with(|| told.recv_timeout(crate::LIMIT)).find_map(Result::err);
    assert_eq!(end, Some(RecvTimeoutError::Disconnected), "裏のスレッドも終わる");
}

/// 打ち込んだ大文字と小文字は、ディスクの上のものと違うことがある。
#[test]
fn a_folder_is_watched_however_it_is_written() {
    if !platform::IGNORE_PATH_CASE {
        return;
    }
    let dir = tempfile::tempdir().expect("temp dir");
    fs::create_dir(dir.path().join("Sub")).expect("dir");
    let (watcher, told) = start();
    watcher.watch(vec![dir.path().to_owned(), dir.path().join("sub")]);
    assert_eq!(told.recv_timeout(crate::LIMIT), Ok(()), "見張り始め");
    settle(&told);
    fs::write(dir.path().join("Sub").join("x.txt"), "x").expect("write");
    // 中のフォルダの時刻が変わった知らせだけでは、足りない OS がある
    settle(&told);
    fs::write(dir.path().join("Sub").join("x.txt"), "xyz").expect("write");
    assert_eq!(told.recv_timeout(crate::LIMIT), Ok(()));
}

/// OS が知らせきれなかったことを、変わっていないことにしない。
#[test]
fn missed_changes_are_still_changes() {
    use notify::event::{AccessKind, CreateKind, Flag};
    use notify::{Error, Event, EventKind};

    let at = |kind| Event::new(kind).add_path("a.txt".into());
    assert_eq!(changed_paths(Ok(at(EventKind::Create(CreateKind::File)))), Some(vec!["a.txt".into()]));
    assert_eq!(changed_paths(Ok(at(EventKind::Access(AccessKind::Read)))), None);
    assert_eq!(changed_paths(Ok(Event::new(EventKind::Other).set_flag(Flag::Rescan))), Some(Vec::new()));
    assert_eq!(changed_paths(Err(Error::generic("overflow"))), Some(Vec::new()));
}

//! 使う人のクリップボードに触らないよう、別のウィンドウ ステーションに移した子プロセスの中だけで試す。

use std::process::Command;
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::StationsAndDesktops::{
    CreateDesktopW, CreateWindowStationW, HDESK, SetProcessWindowStation, SetThreadDesktop,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GWLP_WNDPROC, GetMessageW, HWND_MESSAGE, MSG,
    SetWindowLongPtrW, WM_DESTROYCLIPBOARD,
};

const ALL: u32 = 0x1000_0000; // GENERIC_ALL
/// 混んでいても、待たされたのかどうかが分かる長さ。
const SLOW: Duration = Duration::from_millis(1500);

#[test]
fn in_a_station_of_its_own() {
    let program = std::env::current_exe().expect("test program");
    let args = ["--exact", "clipboard::apart", "--ignored", "--nocapture"];
    let out = Command::new(program).args(args).output().expect("run");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && said.contains("1 passed"),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
#[ignore = "in_a_station_of_its_own が、別のプロセスで動かす"]
fn apart() {
    let desktop = leave_the_users_station();

    // SAFETY: 引数は無くてよい。前に使ったものが残っていることがある。
    unsafe {
        assert!(OpenClipboard(std::ptr::null_mut()) != 0 && EmptyClipboard() != 0);
        CloseClipboard();
    }
    assert_eq!(platform::read_clipboard().expect("empty"), None);
    for text in ["", "a", "日本語\n👨‍👩‍👧\ttab\r\nend", &"x".repeat(3_000_000)] {
        let before = platform::clipboard_version();
        let version = platform::write_clipboard(text).expect("write");
        assert!(version.is_some() && before != version);
        assert_eq!(platform::clipboard_version(), version, "書いた後は変わらない");
        assert_eq!(platform::read_clipboard().expect("read").as_deref(), Some(text));
        assert_eq!(platform::clipboard_version(), version, "読んでも変わらない");
    }

    errors_are_told_and_leave_it_usable(desktop);

    // 前に写したアプリの応答が遅いと、最初の書き込みは待たされる。だから画面のスレッドで呼ばない
    own_slowly(desktop);
    let time = |f: &dyn Fn()| {
        let start = Instant::now();
        f();
        start.elapsed()
    };
    // 渡すと言ったものを渡さないアプリもある。文字が無いのとは違う
    let refused = platform::read_clipboard().expect_err("nothing is handed over");
    assert_ne!(refused.raw_os_error(), Some(0), "「正しく終了しました」は、わけにならない");
    assert!(time(&|| _ = platform::clipboard_version()) < SLOW / 2);
    assert!(time(&|| _ = platform::write_clipboard("mine")) >= SLOW, "前の持ち主を待つ");
    assert!(time(&|| _ = platform::write_clipboard("again")) < SLOW / 2);
}

/// 使えないときは、わけを返し、中身を変えない。その後は、また使える。
fn errors_are_told_and_leave_it_usable(desktop: usize) {
    let read = || platform::read_clipboard();
    platform::write_clipboard("kept").expect("write");
    let version = platform::clipboard_version();
    let ((held, is_held), (release, released)) = (channel(), channel::<()>());
    thread::scope(|scope| {
        scope.spawn(move || {
            let window = window_on(desktop);
            // SAFETY: 窓はこのスレッドのもの。このスレッドが開いて、閉じる。
            unsafe {
                assert!(OpenClipboard(window) != 0);
                held.send(()).expect("held");
                _ = released.recv();
                CloseClipboard();
            }
        });
        is_held.recv().expect("holder");
        let refused = [read().map(drop), platform::write_clipboard("lost").map(drop)];
        drop(release);
        for refused in refused {
            assert_eq!(refused.expect_err("held").kind(), std::io::ErrorKind::PermissionDenied);
        }
    });
    assert_eq!(platform::clipboard_version(), version, "書けなければ、前のものを消さない");
    assert_eq!(read().expect("read").as_deref(), Some("kept"));

    // 終わりの印が無くても、渡された大きさより先は読まない
    put(&[0x61, 0x62]);
    let cut = read().expect("read").expect("text");
    assert!(cut == "ab" || cut == "a", "{cut:?}: OS が、最後を終わりの印に変えることもある");
    // 片割れの文字も、読めないものとして残すだけ
    put(&[0x61, 0xD83D, 0]);
    assert_eq!(read().expect("read").as_deref(), Some("a\u{FFFD}"));
    platform::write_clipboard("again").expect("write");
    assert_eq!(read().expect("read").as_deref(), Some("again"));
}

/// 行儀の悪いアプリの代わりに、`units` をそのまま文字として入れる。空のものは、OS が受け取らない。
fn put(units: &[u16]) {
    // SAFETY: 取った大きさだけ書き、放してから渡す。渡した後は OS のもの。
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, size_of_val(units));
        assert!(!memory.is_null());
        let to = GlobalLock(memory).cast::<u16>();
        assert!(!to.is_null());
        to.copy_from_nonoverlapping(units.as_ptr(), units.len());
        GlobalUnlock(memory);
        assert!(OpenClipboard(std::ptr::null_mut()) != 0);
        assert!(!SetClipboardData(13, memory).is_null());
        CloseClipboard();
    }
}

fn leave_the_users_station() -> usize {
    let name: Vec<u16> = format!("elecxide-{}\0", std::process::id()).encode_utf16().collect();
    let null = std::ptr::null();
    // SAFETY: 名前は NUL で終わり、ほかの引数は無くてよい。失敗は確かめ、使う人の所では続けない。
    unsafe {
        let station = CreateWindowStationW(null, 0, ALL, null.cast());
        assert!(!station.is_null() && SetProcessWindowStation(station) != 0);
        let desktop = CreateDesktopW(name.as_ptr(), null, null.cast(), 0, ALL, null.cast());
        assert!(!desktop.is_null() && SetThreadDesktop(desktop) != 0);
        desktop as usize
    }
}

unsafe extern "system" fn slow(window: *mut core::ffi::c_void, message: u32, w: usize, l: isize) -> isize {
    if message == WM_DESTROYCLIPBOARD {
        thread::sleep(SLOW);
    }
    // SAFETY: 届いたものをそのまま渡す。
    unsafe { DefWindowProcW(window, message, w, l) }
}

/// このスレッドの、見えないウィンドウ。無いと、同じプロセスからは 2 重に開けてしまう。
fn window_on(desktop: usize) -> HWND {
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let (null, none) = (std::ptr::null(), std::ptr::null_mut());
    // SAFETY: OS の持つクラスで、ほかの引数は無くてよい。
    unsafe {
        assert!(SetThreadDesktop(desktop as HDESK) != 0);
        let window =
            CreateWindowExW(0, class.as_ptr(), null, 0, 0, 0, 1, 1, HWND_MESSAGE, none, none, null.cast());
        assert!(!window.is_null());
        window
    }
}

/// 応答の遅いアプリの代わりに、クリップボードを持つ。
fn own_slowly(desktop: usize) {
    let (ready, is_ready) = channel();
    thread::spawn(move || {
        let window = window_on(desktop);
        // SAFETY: 窓はこのスレッドが生きている間使える。
        unsafe {
            SetWindowLongPtrW(window, GWLP_WNDPROC, slow as *const () as isize);
            assert!(OpenClipboard(window) != 0 && EmptyClipboard() != 0);
            SetClipboardData(13, std::ptr::null_mut());
            CloseClipboard();
            ready.send(()).expect("ready");
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                DispatchMessageW(&message);
            }
        }
    });
    is_ready.recv().expect("owner");
}

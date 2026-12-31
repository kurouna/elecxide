//! 見えないウィンドウを作り、OS の知らせが届くことを確かめる。

use std::cell::Cell;
use std::num::NonZeroIsize;
use std::rc::Rc;

use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::Ime::IMN_SETOPENSTATUS;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SendMessageW, WM_IME_NOTIFY, WM_NULL,
};

struct Hidden(HWND);

impl Hidden {
    fn new() -> Self {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let null = std::ptr::null_mut();
        // SAFETY: OS の持つクラスで、名前は NUL で終わる。ほかの引数は無くてよい。
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                1,
                1,
                null,
                null,
                null,
                std::ptr::null(),
            )
        };
        assert!(!hwnd.is_null());
        Self(hwnd)
    }

    fn send(&self, message: u32, w: u32) {
        // SAFETY: 閉じるまで生きているウィンドウ。
        unsafe { SendMessageW(self.0, message, w as usize, 0) };
    }

    fn close(&self) {
        // SAFETY: このスレッドが作ったウィンドウ。もう無ければ失敗するだけ。
        unsafe { DestroyWindow(self.0) };
    }
}

impl HasWindowHandle for Hidden {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let handle = Win32WindowHandle::new(NonZeroIsize::new(self.0 as isize).expect("window"));
        // SAFETY: 借りている間は生きているウィンドウ。
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) })
    }
}

fn counter() -> (Rc<Cell<u32>>, impl Fn() + 'static) {
    let count = Rc::new(Cell::new(0));
    let shared = count.clone();
    (count, move || shared.set(shared.get() + 1))
}

#[test]
fn switching_the_input_method_is_told_until_the_window_closes() {
    let window = Hidden::new();
    let (first, notify) = counter();
    platform::on_ime_change(&window, notify);
    window.send(WM_IME_NOTIFY, IMN_SETOPENSTATUS);
    window.send(WM_NULL, 0);
    assert_eq!(first.get(), 1);

    let (second, notify) = counter();
    platform::on_ime_change(&window, notify);
    assert_eq!(Rc::strong_count(&first), 1, "前に頼んだ分は、もう持たない");
    window.send(WM_IME_NOTIFY, IMN_SETOPENSTATUS);
    assert_eq!((first.get(), second.get()), (1, 1));

    window.close();
    assert_eq!(Rc::strong_count(&second), 1);
    let (late, notify) = counter();
    platform::on_ime_change(&window, notify);
    assert_eq!(Rc::strong_count(&late), 1, "もう無いウィンドウの分は持たない");
}

/// 知らせた相手が、その場でウィンドウを閉じる。
#[test]
fn the_window_may_close_while_it_is_told() {
    let window = Rc::new(Hidden::new());
    let (count, notify) = counter();
    let closing = window.clone();
    platform::on_ime_change(&*window, move || {
        closing.close();
        notify();
    });
    window.send(WM_IME_NOTIFY, IMN_SETOPENSTATUS);
    assert_eq!(count.get(), 1);
    assert_eq!((Rc::strong_count(&window), Rc::strong_count(&count)), (1, 1));
}

/// OS から呼ばれている間のパニックは、そのままではプロセスごと終わる。
#[test]
fn a_bug_of_the_listener_does_not_end_the_program() {
    let window = Hidden::new();
    let (count, notify) = counter();
    let dropped = count.clone();
    let bomb = Bomb(dropped);
    platform::on_ime_change(&window, move || {
        notify();
        assert!(bomb.0.get() > 1, "初めの 1 度だけ失敗する");
    });
    window.send(WM_IME_NOTIFY, IMN_SETOPENSTATUS);
    window.send(WM_IME_NOTIFY, IMN_SETOPENSTATUS);
    assert_eq!(count.get(), 2, "次の知らせは届く");
    // 片付けの失敗も、ウィンドウが閉じるメッセージの中で起こる
    window.close();
    assert_eq!(Rc::strong_count(&count), 1);
}

/// 片付けるときに失敗する。
struct Bomb(Rc<Cell<u32>>);

impl Drop for Bomb {
    fn drop(&mut self) {
        panic!("a bug while cleaning up");
    }
}

/// 接合点もリンクとして扱う。作るのに特別な権利は要らない。
#[test]
fn a_junction_is_a_link_to_a_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (real, link) = (dir.path().join("real"), dir.path().join("link"));
    std::fs::create_dir(&real).expect("dir");
    let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).args([&link, &real]).output();
    assert!(made.expect("cmd").status.success());
    let kind = |path| std::fs::symlink_metadata(path).expect("metadata").file_type();
    assert!(platform::is_dir_link(kind(&link), &link) && !platform::is_dir_link(kind(&real), &real));
}

/// explorer とごみ箱は、`/` や `\\?\` の付いたパスを読めない。
#[test]
fn paths_are_written_as_the_shell_reads_them() {
    for (path, plain) in [
        (r"C:/a/b.txt", r"C:\a\b.txt"),
        (r"\\?\c:\a\日本.txt", r"C:\a\日本.txt"),
        (r"\\host\share\a.txt", r"\\host\share\a.txt"),
        (r"\\?\UNC\host\share\a.txt", r"\\host\share\a.txt"),
        (r"C:\", r"C:\"),
    ] {
        assert_eq!(platform::plain_path(path.as_ref()).as_os_str(), plain, "{path}");
    }
}

/// 終わりの `.` と空白は、Windows が取り除いて読む。`a.` を捨てると `a` が消える。
#[test]
fn names_that_windows_reads_as_another_are_not_exact() {
    for path in [r"C:\a\foo.", r"C:\a\foo ", r"\\?\C:\a\foo.", r"C:\a.\foo"] {
        assert!(!platform::is_exact(path.as_ref()), "{path:?}");
    }
    assert!(platform::is_exact(r"C:\a\.foo".as_ref()));
}

/// ポートを聞いているのが誰かは、OS が知っている。
#[test]
fn the_owner_of_a_port_is_known() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let port = listener.local_addr().expect("address").port();
    let me = std::process::id();
    assert!(platform::is_heard_only_by(port, me));
    assert!(!platform::is_heard_only_by(port, me + 1), "ほかのプロセスのもの");
    drop(listener);
    assert!(!platform::is_heard_only_by(port, me), "もう誰も聞いていない");
}

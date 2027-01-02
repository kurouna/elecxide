//! 見えないウィンドウを作り、OS の知らせが届くことを確かめる。

use std::cell::Cell;
use std::num::NonZeroIsize;
use std::path::Path;
use std::rc::Rc;

use platform::stage::Stage;
use platform::{Tray, TrayEvent, TrayText};
use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::Ime::{IMN_SETOPENSTATUS, ImmAssociateContextEx};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_CONVERT, VK_F23, VK_F24, VK_OEM_AUTO, VK_OEM_ENLW};
use windows_sys::Win32::UI::Shell::NIN_SELECT;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, FindWindowW, IsWindowVisible, MSG, PM_REMOVE, PeekMessageW,
    RegisterWindowMessageW, SendMessageW, WM_APP, WM_CLOSE, WM_IME_NOTIFY, WM_KEYDOWN, WM_NULL,
    WM_QUERYENDSESSION, WM_USER,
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

    /// 列に入った打鍵。
    fn queued_keys(&self) -> Vec<u16> {
        let mut keys = Vec::new();
        // SAFETY: `MSG` は数だけの構造体で、0 で始めてよい。呼び出しの間だけ書かれる。
        unsafe {
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&mut message, self.0, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE) != 0 {
                keys.push(message.wParam as u16);
            }
        }
        keys
    }

    /// gpui と同じやり方で、OS の IME を外す。
    fn leave_ime(&self) {
        // SAFETY: このテストが作ったウィンドウ。NULL は「何もつながない」。
        unsafe { ImmAssociateContextEx(self.0, std::ptr::null_mut(), 0) };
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

/// gpui は、ウィンドウに届く前の列で打鍵を見る。だから替えたキーは、列から取り出せなければならない。
#[test]
fn the_keys_of_a_japanese_keyboard_come_back_in_the_queue() {
    let window = Hidden::new();
    platform::on_ime_change(&window, || ());
    window.send(WM_KEYDOWN, VK_CONVERT.into());
    window.send(WM_KEYDOWN, VK_OEM_AUTO.into());
    assert_eq!(window.queued_keys(), [], "IME をつないでいる間は、どちらも IME のもの");
    window.leave_ime();
    window.send(WM_KEYDOWN, VK_CONVERT.into());
    window.send(WM_KEYDOWN, VK_OEM_AUTO.into());
    window.send(WM_KEYDOWN, VK_OEM_ENLW.into());
    window.send(WM_KEYDOWN, VK_F24.into());
    assert_eq!(window.queued_keys(), [VK_F24, VK_F23, VK_F23], "入れ直したものは、もう替えない");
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

/// ウイルス対策などが一瞬つかんだだけで、保存や片付けを失敗にしない。
#[test]
fn a_file_held_for_a_moment_is_tried_again() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "a").expect("write");
    let hold = || {
        std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::File::options().read(true), 0).open(&path)
    };
    let mut held = Some(hold().expect("open"));
    let mut tries = 0;
    let removed = platform::patiently(|| {
        tries += 1;
        if tries == 3 {
            held = None;
        }
        std::fs::remove_file(&path)
    });
    assert_eq!((removed.is_ok(), tries, held.is_none()), (true, 3, true));

    // 置き換えも付け替えも、離されるまで待つ。離すのは、何度か断られた後
    type Put = fn(&Path, &Path) -> std::io::Result<()>;
    let replace: Put = |new, target| platform::replace_file(new, target, || Ok(()));
    for put in [replace, platform::rename] {
        let new = dir.path().join("new.txt");
        std::fs::write(&new, "new").expect("write");
        std::fs::write(&path, "old").expect("write");
        let held = hold().expect("open");
        std::thread::scope(|scope| {
            scope.spawn(move || {
                std::thread::sleep(constants::files::BUSY_WAIT);
                drop(held);
            });
            put(&new, &path).expect("put");
        });
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "new");
    }
    std::fs::remove_file(&path).expect("remove");

    // 無いものは、待っても現れない
    let mut tries = 0;
    let missing = platform::patiently(|| {
        tries += 1;
        std::fs::remove_file(&path)
    });
    assert_eq!((missing.is_err(), tries), (true, 1));

    std::fs::write(&path, "a").expect("write");
    let _held = hold().expect("open");
    let mut tries = 0;
    let refused = platform::patiently(|| {
        tries += 1;
        std::fs::remove_file(&path)
    });
    assert_eq!((refused.is_err(), tries), (true, constants::files::BUSY_TRIES));
}

/// 見えない画面で働く。使う人の通知領域にも、手前のウィンドウにも触れない。
fn on_a_stage(name: &str, act: impl FnOnce() + Send + 'static) {
    let name = name.to_owned();
    let run = move || {
        let _stage = Stage::new(&name).expect("a hidden desktop");
        act();
    };
    if let Err(panic) = std::thread::spawn(run).join() {
        std::panic::resume_unwind(panic);
    }
}

/// アイコンの知らせに付ける番号。`platform::tray` と同じもの。
const TOLD: u32 = WM_APP + 1;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// 名前で見つけた、見えないウィンドウに送る。
fn tell(config: &Path, message: u32, what: isize) {
    let title = wide(&format!("elecxide tray {}", config.display()).to_lowercase());
    // SAFETY: 題は NUL で終わる。見つからなければ、何も送られない。
    unsafe { SendMessageW(FindWindowW(std::ptr::null(), title.as_ptr()), message, 0, what) };
}

/// アイコンにしたことを知らせる。
fn ask(config: &Path, what: u32) {
    tell(config, TOLD, what as isize);
}

fn is_visible(window: &Hidden) -> bool {
    // SAFETY: 生きているウィンドウ。
    unsafe { IsWindowVisible(window.0) != 0 }
}

fn hide(tray: &Tray, window: &Hidden) {
    tray.hide_window();
    window.queued_keys();
    assert!(!is_visible(window), "隠す頼みは、次に知らせを読むときに効く");
}

#[test]
fn the_tray_icon_brings_the_window_back() {
    on_a_stage("tray", || {
        let (window, config) = (Hidden::new(), Path::new("C:/A/config"));
        let told = Rc::new(Cell::new(None));
        let heard = told.clone();
        let text = TrayText { name: "test", show: "Show", quit: "Quit" };
        let tray = Tray::new(&window, text, config, move |event| heard.set(Some(event))).expect("tray");
        assert!(!tray.is_shown(), "通知領域の無い画面");
        assert!(!platform::summon(config), "起動の途中で、まだ見えないもの");
        for what in [NIN_SELECT, NIN_SELECT | 1, WM_USER + 5] {
            ask(config, what);
            assert_eq!((told.take(), is_visible(&window)), (Some(TrayEvent::Show), true));
            hide(&tray, &window);
        }
        ask(config, WM_KEYDOWN);
        assert_eq!(told.take(), None);

        // すべてのウィンドウを閉じて回る道具があっても、隠れたものを出せる
        tell(config, WM_CLOSE, 0);
        assert!(platform::summon(config));
        assert_eq!((told.take(), is_visible(&window)), (Some(TrayEvent::Show), true));
        hide(&tray, &window);
        // エクスプローラーが起き直った。アイコンを出し直せなければ、隠したままにしない
        // SAFETY: 名前は NUL で終わり、呼び出しの間だけ読まれる。
        let restarted = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
        tell(config, restarted, 0);
        assert_eq!((told.take(), is_visible(&window)), (Some(TrayEvent::Show), true));
        hide(&tray, &window);

        // 同じ設定で、もう 1 つ見えているもの
        let (seen, untold) = (Hidden::new(), Rc::new(Cell::new(None)));
        let heard = untold.clone();
        let text = TrayText { name: "test", show: "Show", quit: "Quit" };
        let another = Tray::new(&seen, text, config, move |event| heard.set(Some(event))).expect("tray");
        assert!(!platform::summon(Path::new("C:/B/config")), "別の設定で動いているもの");
        assert!(platform::summon(Path::new("C:/a/Config")), "後から起こすと、隠れているものが出る");
        assert_eq!((told.take(), is_visible(&window)), (Some(TrayEvent::Show), true));
        assert!(!platform::summon(config), "見えているなら、もう 1 つ開いてよい");

        hide(&tray, &window);
        hide(&another, &seen);
        assert!(platform::summon(config) && platform::summon(config) && !platform::summon(config));
        assert_eq!((told.take(), untold.take()), (Some(TrayEvent::Show), Some(TrayEvent::Show)), "1 つずつ");
        drop(another);
        seen.close();

        drop(tray);
        assert_eq!(Rc::strong_count(&told), 1);
        assert!(!platform::summon(config));
        window.close();
    });
}

/// 保存していないものがある間は、黙って終わらされない。
#[test]
fn shutting_down_can_be_held() {
    on_a_stage("shutdown", || {
        let window = Hidden::new();
        // SAFETY: 閉じるまで生きているウィンドウ。
        let may_end = || unsafe { SendMessageW(window.0, WM_QUERYENDSESSION, 0, 0) } != 0;
        assert!(may_end());
        platform::hold_shutdown(&window, Some("Unsaved"));
        assert!(!may_end() && is_visible(&window), "わけを見せるために、出てくる");
        platform::hold_shutdown(&window, None);
        assert!(may_end());
        platform::hold_shutdown(&window, Some("Unsaved"));
        window.close();
    });
}

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::FileType;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::FileTypeExt;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::rc::Rc;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject,
};
use windows_sys::Win32::UI::Input::Ime::{
    CANDIDATEFORM, CFS_EXCLUDE, HIMC, IME_CMODE_NATIVE, IMN_SETCONVERSIONMODE, IMN_SETOPENSTATUS,
    ImmGetContext, ImmGetConversionStatus, ImmGetOpenStatus, ImmIsIME, ImmReleaseContext,
    ImmSetCandidateWindow, ImmSetOpenStatus,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
    FOF_WANTNUKEWARNING, RemoveWindowSubclass, SHFILEOPSTRUCTW, SHFileOperationW, SetWindowSubclass,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_IME_NOTIFY, WM_INPUTLANGCHANGE, WM_NCDESTROY};

use crate::Area;

pub const HOME_VARIABLE: &str = "USERPROFILE";
pub const LINE_ENDING: &str = "\r\n";
pub const IGNORE_PATH_CASE: bool = true;
/// 見張っているフォルダの、上のフォルダの名前を変えられないか。
pub const WATCH_BLOCKS_RENAME: bool = true;
/// 先にあるものを使う。elecxzy と同じ並び。
pub const FONTS: &[&str] =
    &["JetBrains Mono", "Consolas", "Noto Sans JP", "BIZ UDGothic", "Meiryo", "Yu Gothic"];

/// 子プロセスに新しいコンソールを開かせない。
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(crate) fn config_root() -> PathBuf {
    std::env::var_os("APPDATA").map_or_else(crate::home_dir, PathBuf::from)
}

pub fn hide_console(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}

/// 子プロセスと、それが起こしたものすべて。手放しても、動いているものは終わらない。
pub struct Tree(HANDLE);

impl Tree {
    pub fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        let child = command.spawn()?;
        // SAFETY: 名前も権限も指定しない。失敗すれば NULL が返り、下の呼び出しは何もせずに失敗する。
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        // SAFETY: どちらのハンドルも、この間は生きている。入れられなければ、`kill` が子だけを終わらせる。
        unsafe { AssignProcessToJobObject(job, child.as_raw_handle()) };
        Ok((child, Self(job)))
    }

    pub fn kill(&self, child: &mut Child) {
        if !self.0.is_null() {
            // SAFETY: `spawn` が作ったハンドルで、手放すまで生きている。
            unsafe { TerminateJobObject(self.0, 1) };
        }
        // もう終わっていれば、することが無い
        let _ = child.kill();
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `spawn` が作ったハンドルで、手放すのは 1 度だけ。
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// フォルダへのリンクか。リンクの先には触らない (先がネットワークなら、触るだけで認証情報が送られる)。
pub fn is_dir_link(file_type: FileType, _path: &Path) -> bool {
    file_type.is_symlink_dir()
}

fn hwnd(window: &impl HasWindowHandle) -> Option<HWND> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as HWND),
        _ => None,
    }
}

/// 次の画面更新を待たずに描かせる。
pub fn request_redraw(window: &impl HasWindowHandle) {
    if let Some(hwnd) = hwnd(window) {
        // SAFETY: `hwnd` は借りている間は生きているウィンドウ。長方形の NULL は「全体」。
        unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
    }
}

/// タイトルバーの色を替える。古い Windows では何も起こらない。
pub fn color_title_bar(window: &impl HasWindowHandle, background: [u8; 3], text: [u8; 3], dark: bool) {
    let Some(hwnd) = hwnd(window) else { return };
    let color = |[r, g, b]: [u8; 3]| u32::from_le_bytes([r, g, b, 0]);
    let attributes = [
        (DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(dark)),
        (DWMWA_CAPTION_COLOR, color(background)),
        (DWMWA_TEXT_COLOR, color(text)),
    ];
    for (attribute, value) in attributes {
        // SAFETY: `hwnd` は生きているウィンドウ。どの属性も 4 バイトの値で、呼び出しの間だけ読まれる。
        unsafe { DwmSetWindowAttribute(hwnd, attribute as u32, (&raw const value).cast(), 4) };
    }
}

fn with_ime(window: &impl HasWindowHandle, run: impl FnOnce(HIMC)) {
    let Some(hwnd) = hwnd(window) else { return };
    // SAFETY: `hwnd` は生きているウィンドウ。NULL でない入力コンテキストは、使った後に必ず返す。
    unsafe {
        let context = ImmGetContext(hwnd);
        if !context.is_null() {
            run(context);
            ImmReleaseContext(hwnd, context);
        }
    }
}

/// 変換中の文字の範囲を IME に伝え、候補をその上下に出させる。
pub fn set_composition_area(window: &impl HasWindowHandle, area: Area) {
    with_ime(window, |context| {
        let form = CANDIDATEFORM {
            dwIndex: 0,
            dwStyle: CFS_EXCLUDE,
            ptCurrentPos: POINT { x: area.left, y: area.top },
            rcArea: RECT { left: area.left, top: area.top, right: area.right, bottom: area.bottom },
        };
        // SAFETY: `context` は有効で、`form` は呼び出しの間だけ読まれる。
        unsafe { ImmSetCandidateWindow(context, &form) };
    });
}

pub fn toggle_ime(window: &impl HasWindowHandle) {
    // SAFETY: `context` は `with_ime` が有効なものだけを渡す。
    with_ime(window, |context| unsafe {
        ImmSetOpenStatus(context, i32::from(ImmGetOpenStatus(context) == 0));
    });
}

/// 打った文字が日本語になるか。IME が無ければ `None`。
pub fn ime_writes_japanese(window: &impl HasWindowHandle) -> Option<bool> {
    // SAFETY: 0 は今のスレッド。返るのは値だけで、片付けは要らない。
    let has_ime = unsafe { ImmIsIME(GetKeyboardLayout(0)) } != 0;
    let mut writes = false;
    with_ime(window, |context| {
        let mut mode = 0;
        // SAFETY: `context` は `with_ime` が有効なものだけを渡し、`mode` は呼び出しの間生きている。NULL は「要らない」。
        let is_known = unsafe { ImmGetConversionStatus(context, &mut mode, std::ptr::null_mut()) } != 0;
        // SAFETY: 同上。
        let is_open = unsafe { ImmGetOpenStatus(context) } != 0;
        writes = is_open && (!is_known || mode & IME_CMODE_NATIVE != 0);
    });
    has_ime.then_some(writes)
}

type Notify = Rc<dyn Fn()>;

thread_local! {
    /// IME の切り替わりを知らせる相手。ウィンドウの番号で引く。
    ///
    /// OS に渡すのは番号だけにする。渡した先でいつ使われるかを、こちらでは決められない。
    static LISTENERS: RefCell<HashMap<usize, Notify>> = RefCell::default();
}

/// IME が切り替わるたびに `notify` を呼ぶ。ウィンドウが閉じるまで続く。もう一度呼ぶと、前の分と替わる。
///
/// メッセージの途中で呼ぶので、`notify` は知らせを置くだけにする。
pub fn on_ime_change(window: &impl HasWindowHandle, notify: impl Fn() + 'static) {
    let Some(hwnd) = hwnd(window) else { return };
    // SAFETY: `watch_ime` は渡した数を使わず、ウィンドウが消えるときに自分を外す。消えたウィンドウなら失敗する。
    if unsafe { SetWindowSubclass(hwnd, Some(watch_ime), 1, 0) } != 0 {
        listen(hwnd, Some(Rc::new(notify)));
    }
}

fn listen(hwnd: HWND, notify: Option<Notify>) {
    let old = LISTENERS.with_borrow_mut(|all| match notify {
        Some(notify) => all.insert(hwnd as usize, notify),
        None => all.remove(&(hwnd as usize)),
    });
    // 前の相手の片付けがまたここを呼んでも、もう借りていない
    drop(old);
}

/// SAFETY: `on_ime_change` が登録したものだけが、OS から呼ばれる。
unsafe extern "system" fn watch_ime(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: 引数はそのまま次へ渡す。
    let result = unsafe { DefSubclassProc(hwnd, message, w, l) };
    let is_switch =
        message == WM_IME_NOTIFY && matches!(u32::try_from(w), Ok(IMN_SETOPENSTATUS | IMN_SETCONVERSIONMODE));
    if is_switch || message == WM_INPUTLANGCHANGE {
        // 呼んでいる間にウィンドウが消えてもよいように、自分でも持っておく
        let notify = LISTENERS.with_borrow(|all| all.get(&(hwnd as usize)).cloned());
        if let Some(notify) = notify {
            notify();
        }
    }
    if message == WM_NCDESTROY {
        // SAFETY: ウィンドウの最後のメッセージで、この後は呼ばれない。
        unsafe { RemoveWindowSubclass(hwnd, Some(watch_ime), id) };
        listen(hwnd, None);
    }
    result
}

/// OS のファイルの一覧で見せる。
pub fn reveal(path: &Path) {
    // explorer は、引用符が `/select,` の後ろだけを囲んでいないと読めない。パスに引用符は使えない
    let mut select = OsString::from("/select,\"");
    select.push(path);
    select.push("\"");
    // 開けなくても、編集には差し支えない
    let _ = Command::new("explorer.exe").raw_arg(select).spawn();
}

/// ごみ箱に入れる。ごみ箱に入れられず消えてしまうときは、OS が確かめる。
pub(crate) fn trash(path: &Path) -> io::Result<()> {
    // 名前の並びなので、最後に NUL をもう 1 つ置く
    let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let flags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_WANTNUKEWARNING;
    let mut order = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        pTo: std::ptr::null(),
        fFlags: flags as u16,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };
    // SAFETY: `from` は 2 つの NUL で終わり、呼び出しの間生きている。`hwnd` の NULL は「親は無い」。
    let failed = unsafe { SHFileOperationW(&mut order) };
    match (failed, order.fAnyOperationsAborted) {
        (0, 0) => Ok(()),
        (0, _) => Err(io::Error::from(io::ErrorKind::Interrupted)),
        // 返るのは、この関数だけの番号
        (code, _) => Err(io::Error::other(format!("the shell refused ({code:#x})"))),
    }
}

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::FileType;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::FileTypeExt;
use std::os::windows::process::CommandExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::Command;
use std::ptr::null_mut;
use std::rc::Rc;
use std::time::Duration;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION,
    ERROR_UNABLE_TO_REMOVE_REPLACED, ERROR_USER_MAPPED_FILE, FILETIME, HWND, LPARAM, LRESULT, MAX_PATH,
    NO_ERROR, POINT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows_sys::Win32::Networking::WinSock::AF_INET;
use windows_sys::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
use windows_sys::Win32::Storage::FileSystem::{
    REPLACEFILE_IGNORE_ACL_ERRORS, REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW,
};
use windows_sys::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY,
    OFN_NOCHANGEDIR, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Input::Ime::{
    CANDIDATEFORM, CFS_EXCLUDE, CPS_CANCEL, HIMC, IME_CMODE_NATIVE, IMN_SETCONVERSIONMODE, IMN_SETOPENSTATUS,
    ImmGetContext, ImmGetConversionStatus, ImmGetOpenStatus, ImmIsIME, ImmNotifyIME, ImmReleaseContext,
    ImmSetCandidateWindow, ImmSetOpenStatus, NI_COMPOSITIONSTR,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, VK_CONVERT, VK_F23, VK_F24, VK_KANJI, VK_OEM_AUTO, VK_OEM_ENLW,
};
use windows_sys::Win32::UI::Shell::{
    ASSOCF_IS_PROTOCOL, ASSOCSTR_EXECUTABLE, AssocQueryStringW, DefSubclassProc, FO_DELETE, FOF_ALLOWUNDO,
    FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING, RemoveWindowSubclass,
    SHFILEOPSTRUCTW, SHFileOperationW, SetWindowSubclass,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FLASHW_TIMERNOFG, FLASHW_TRAY, FLASHWINFO, FlashWindowEx, IsIconic, MB_ICONERROR, MB_OK, MessageBoxW,
    PostMessageW, WM_IME_NOTIFY, WM_INPUTLANGCHANGE, WM_KEYDOWN, WM_NCDESTROY,
};

// 外に見せるものは `lib.rs` が選ぶ
pub use crate::tray::*;

use crate::Area;
use crate::listeners::{are_all, of_tcp_table};

pub const LINE_ENDING: &str = "\r\n";
/// 長いパスの上限 (UTF-16 の数)。
const LONGEST_PATH: usize = 0x8000;
pub const IGNORE_PATH_CASE: bool = true;
/// 見張っているフォルダの、上のフォルダの名前を変えられないか。
pub const WATCH_BLOCKS_RENAME: bool = true;
pub const KEYS: constants::keys::KeyNames = constants::keys::WINDOWS;
/// 設定によらない書体。
pub const FONTS: constants::ui::Fonts = constants::ui::WINDOWS_FONTS;

pub(crate) fn config_root() -> Option<PathBuf> {
    crate::folder_named("APPDATA").or_else(|| Some(crate::home_dir()?.join("AppData").join("Roaming")))
}

/// コンソールが無いので、書き出しただけでは見えない。
pub(crate) fn alarm(message: &str) {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (message, title) = (wide(message), wide(crate::APP_NAME));
    // SAFETY: どちらも NUL で終わり、呼び出しの間生きている。親のウィンドウは無くてよい。
    unsafe { MessageBoxW(std::ptr::null_mut(), message.as_ptr(), title.as_ptr(), MB_ICONERROR | MB_OK) };
}

/// 書いたとおりの名前として読まれるか。終わりの `.` と空白は取り除いて読まれるので、`a.` は `a` を指してしまう。
pub fn is_literal(name: &str) -> bool {
    !name.ends_with(['.', ' '])
}

/// フォルダへのリンクか。リンクの先には触らない (先がネットワークなら、触るだけで認証情報が送られる)。
pub fn is_dir_link(file_type: FileType, _path: &Path) -> bool {
    file_type.is_symlink_dir()
}

pub(crate) fn hwnd(window: &impl HasWindowHandle) -> Option<HWND> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as HWND),
        _ => None,
    }
}

/// 最小化している間は、ウィンドウの場所も最大化していたかも、読めない。
pub fn is_minimized(window: &impl HasWindowHandle) -> bool {
    // SAFETY: `hwnd` は借りている間は生きているウィンドウ。
    hwnd(window).is_some_and(|hwnd| unsafe { IsIconic(hwnd) } != 0)
}

/// 光らせる回数。その後は、色を付けたまま待つ。
const FLASHES: u32 = 3;

/// 手前に出るまで、タスクバーのボタンを光らせる。
pub fn attract(window: &impl HasWindowHandle) {
    let Some(hwnd) = hwnd(window) else { return };
    let flash = FLASHWINFO {
        cbSize: size_of::<FLASHWINFO>() as u32,
        hwnd,
        dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
        uCount: FLASHES,
        dwTimeout: 0,
    };
    // SAFETY: `flash` は呼び出しの間だけ読まれる。消えたウィンドウなら、何も起こらない。
    unsafe { FlashWindowEx(&flash) };
}

/// `dir` を見せるところから始める、開くファイルを選ぶ画面を出す。閉じたら、裏のスレッドから `answer` を呼ぶ。
pub fn file_picker(
    window: &impl HasWindowHandle,
    dir: &Path,
    answer: impl FnOnce(io::Result<Option<PathBuf>>) + Send + 'static,
) -> bool {
    let Some(owner) = hwnd(window).map(HWND::expose_provenance) else { return false };
    let dir: Vec<u16> = crate::plain_path(dir).as_os_str().encode_wide().chain([0]).collect();
    // 閉じるまで戻らないので、専用のスレッドで出す。その間も、親は OS の知らせに応え続けなければならない。
    // 作ったばかりのスレッドなら、COM をほかの使い方で始めてあることも無い
    std::thread::spawn(move || answer(pick(owner, &dir)));
    true
}

/// `owner` は親のウィンドウ、`dir` は 0 で終わる名前。
fn pick(owner: usize, dir: &[u16]) -> io::Result<Option<PathBuf>> {
    let mut file = vec![0; LONGEST_PATH];
    let mut options = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: std::ptr::with_exposed_provenance_mut(owner),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrInitialDir: dir.as_ptr(),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // SAFETY: 引数は NULL と決まっている。うまくいったときだけ、同じスレッドで閉じる。
    let started = unsafe { OleInitialize(std::ptr::null()) };
    if started < 0 {
        return Err(io::Error::other(format!("cannot start COM {started:#x}")));
    }
    // SAFETY: 指しているものは、どれも呼び出しの間生きている。親が先に消えていれば、失敗して戻る。
    let is_chosen = unsafe { GetOpenFileNameW(&raw mut options) } != 0;
    // SAFETY: 引数は無い。0 なら、選ばずに閉じただけ。
    let error = if is_chosen { 0 } else { unsafe { CommDlgExtendedError() } };
    // SAFETY: 上の `OleInitialize` と対になる。
    unsafe { OleUninitialize() };
    match (is_chosen, error) {
        (true, _) => {
            let end = file.iter().position(|c| *c == 0).unwrap_or(file.len());
            Ok(Some(OsString::from_wide(&file[..end]).into()))
        }
        (false, 0) => Ok(None),
        (false, error) => Err(io::Error::other(format!("common dialog error {error:#x}"))),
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

/// 設定の場所は、環境ではなく OS が決める。
pub fn move_settings(_command: &mut Command, _root: &Path, _home: &Path) -> bool {
    false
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

/// IME が変換している文字を、本文に入れずに捨てさせる。
pub fn drop_composition(window: &impl HasWindowHandle) {
    // SAFETY: `context` は `with_ime` が有効なものだけを渡す。
    with_ime(window, |context| unsafe {
        ImmNotifyIME(context, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
    });
}

/// 頼む方法の無い OS では `false`。
pub fn toggle_ime(window: &impl HasWindowHandle) -> bool {
    // SAFETY: `context` は `with_ime` が有効なものだけを渡す。
    with_ime(window, |context| unsafe {
        ImmSetOpenStatus(context, i32::from(ImmGetOpenStatus(context) == 0));
    });
    true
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
/// 「変換」と「半角/全角」のキーは gpui が捨ててしまうので、ここで `KEYS` の名前のものに替えて渡す。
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

/// gpui が捨てるキーを、代わりに渡す番号。
fn passed_key(hwnd: HWND, key: WPARAM) -> Option<u16> {
    let passed = match u16::try_from(key) {
        Ok(VK_CONVERT) => VK_F24,
        Ok(VK_KANJI | VK_OEM_AUTO | VK_OEM_ENLW) => VK_F23,
        _ => return None,
    };
    // IME を外していなければ、切り替えるのも変換し直すのも IME の仕事。両方が切り替えると元に戻る
    (!has_ime(hwnd)).then_some(passed)
}

/// OS の IME をつないでいるか。
fn has_ime(hwnd: HWND) -> bool {
    // SAFETY: `hwnd` は生きているウィンドウ。NULL でない入力コンテキストは、すぐに返す。
    unsafe {
        let context = ImmGetContext(hwnd);
        !context.is_null() && ImmReleaseContext(hwnd, context) != 0
    }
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
    if message == WM_KEYDOWN
        && let Some(key) = passed_key(hwnd, w)
    {
        // gpui は、ウィンドウに渡す前の列で打鍵を見る。替えたものは列に入れ直す。打鍵より先に取り出されるので、順は変わらない
        // SAFETY: `hwnd` は生きているウィンドウ。打鍵の知らせが運ぶのは数だけ。
        if unsafe { PostMessageW(hwnd, WM_KEYDOWN, key.into(), l) } != 0 {
            return 0;
        }
    }
    // SAFETY: 引数はそのまま次へ渡す。
    let result = unsafe { DefSubclassProc(hwnd, message, w, l) };
    let is_switch =
        message == WM_IME_NOTIFY && matches!(u32::try_from(w), Ok(IMN_SETOPENSTATUS | IMN_SETCONVERSIONMODE));
    if is_switch || message == WM_INPUTLANGCHANGE {
        // 呼んでいる間にウィンドウが消えてもよいように、自分でも持っておく
        guard(|| {
            let notify = LISTENERS.with_borrow(|all| all.get(&(hwnd as usize)).cloned());
            if let Some(notify) = notify {
                notify();
            }
        });
    }
    if message == WM_NCDESTROY {
        // SAFETY: ウィンドウの最後のメッセージで、この後は呼ばれない。
        unsafe { RemoveWindowSubclass(hwnd, Some(watch_ime), id) };
        guard(|| listen(hwnd, None));
    }
    result
}

/// OS から呼ばれている間のパニックは、外へ出ると、保存していないものごとプロセスを終わらせる。1 度の知らせを諦めて続ける。
pub(crate) fn guard(run: impl FnOnce()) {
    // 何が起きたかは、パニックの知らせがもう書いている。ここで持つものは、どこで止まっても壊れない
    let _ = catch_unwind(AssertUnwindSafe(run));
}

pub(crate) fn reveal_command(path: &Path) -> Command {
    // explorer は、引用符が `/select,` の後ろだけを囲んでいないと読めない。パスに引用符は使えない
    let mut select = OsString::from("/select,\"");
    select.push(path);
    select.push("\"");
    let mut command = Command::new("explorer.exe");
    command.raw_arg(select);
    command
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// ほかのプログラムがファイルをつかんでいるせいか。消えかけのファイルには「アクセスできない」と答える。
pub(crate) fn is_busy(error: &io::Error) -> bool {
    const BUSY: &[u32] = &[
        ERROR_ACCESS_DENIED,
        ERROR_SHARING_VIOLATION,
        ERROR_LOCK_VIOLATION,
        ERROR_UNABLE_TO_REMOVE_REPLACED,
        ERROR_USER_MAPPED_FILE,
    ];
    error.raw_os_error().is_some_and(|code| BUSY.contains(&code.cast_unsigned()))
}

/// OS が書かせてくれるか。権利の一覧は読み解かず、書くつもりで開いてみる。中身も日時も変わらない。
pub(crate) fn may_write(path: &Path) -> bool {
    let opened = std::fs::File::options().write(true).open(path);
    opened.err().is_none_or(|e| e.raw_os_error() != Some(ERROR_ACCESS_DENIED as i32))
}

/// 260 文字を超えるパスも受け取らせる形 (`\\?\`)。短いものは、そのまま。
fn long(path: &Path) -> io::Result<Vec<u16>> {
    let path = std::path::absolute(path)?;
    if wide(&path).len() <= MAX_PATH as usize {
        return Ok(wide(&path));
    }
    let Some(Component::Prefix(prefix)) = path.components().next() else { return Ok(wide(&path)) };
    let head: OsString = match prefix.kind() {
        Prefix::Disk(_) => [r"\\?\".as_ref(), prefix.as_os_str()].into_iter().collect(),
        Prefix::UNC(host, share) => [r"\\?\UNC\".as_ref(), host, r"\".as_ref(), share].into_iter().collect(),
        _ => return Ok(wide(&path)),
    };
    let rest: PathBuf = path.components().skip(1).collect();
    Ok(head.encode_wide().chain(wide(&rest)).collect())
}

pub(crate) fn replace_file(new: &Path, target: &Path) -> io::Result<()> {
    let (new, target) = (long(new)?, long(target)?);
    let flags = REPLACEFILE_IGNORE_MERGE_ERRORS | REPLACEFILE_IGNORE_ACL_ERRORS;
    use std::ptr::null;
    // SAFETY: どちらの名前も NUL で終わり、呼び出しの間生きている。写しを残さないなら、3 つ目は NULL でよい。
    let done = unsafe { ReplaceFileW(target.as_ptr(), new.as_ptr(), null(), flags, null(), null()) };
    if done == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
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

/// 標準のブラウザの実行ファイル。
///
/// ファイルを OS に開かせると、ブラウザではなく `.html` に決めたプログラム (このエディタのこともある) で開く。
fn browser() -> Option<PathBuf> {
    let http: Vec<u16> = "http".encode_utf16().chain([0]).collect();
    let mut name = [0u16; 1024];
    let mut len = name.len() as u32;
    // SAFETY: `http` は NUL で終わり、`len` は `name` に書ける長さ。どちらも呼び出しの間生きている。
    let result = unsafe {
        AssocQueryStringW(
            ASSOCF_IS_PROTOCOL,
            ASSOCSTR_EXECUTABLE,
            http.as_ptr(),
            std::ptr::null(),
            name.as_mut_ptr(),
            &mut len,
        )
    };
    let end = name.iter().position(|c| *c == 0)?;
    (result == 0 && end > 0).then(|| OsString::from_wide(&name[..end]).into())
}

pub(crate) fn browse_command(path: &Path) -> io::Result<Command> {
    let program = browser().ok_or_else(|| io::Error::other("no default browser was found"))?;
    let mut command = Command::new(program);
    command.arg(path);
    Ok(command)
}

pub(crate) fn pdf_browsers() -> Vec<PathBuf> {
    /// 入れる所。1 人のために入れたものは、最後のものの下にある。
    const ROOTS: [&str; 3] = ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"];
    /// Edge は、Windows に初めから入っている。
    const PROGRAMS: [&str; 2] =
        [r"Microsoft\Edge\Application\msedge.exe", r"Google\Chrome\Application\chrome.exe"];
    let roots: Vec<_> = ROOTS.into_iter().filter_map(crate::folder_named).collect();
    PROGRAMS.iter().flat_map(|program| roots.iter().map(move |root| root.join(program))).collect()
}

/// 親のフォルダの権利を継ぐ。一時フォルダは、使う人ごとに分かれている。
pub(crate) fn create_private_dir(path: &Path) -> io::Result<()> {
    std::fs::create_dir(path)
}

/// この PC の IPv4 のポート `port` を聞いているのが、プロセス `id` だけか。
pub fn is_heard_only_by(port: u16, id: u32) -> bool {
    are_all(tcp_table().and_then(|table| of_tcp_table(&table, port)), |owner| *owner == id)
}

/// IPv4 のポートを聞いているものの表。
fn tcp_table() -> Option<Vec<u32>> {
    /// 表の大きさは、読む間にも変わる。何度か読み直す。
    const TRIES: usize = 4;
    /// 間に増えても足りるように、多めに取る分。
    const SPARE: usize = 16 * size_of::<MIB_TCPROW_OWNER_PID>() / size_of::<u32>();
    let mut table: Vec<u32> = Vec::new();
    for _ in 0..TRIES {
        let mut bytes = u32::try_from(size_of_val(&*table)).ok()?;
        let start = if table.is_empty() { null_mut() } else { table.as_mut_ptr().cast() };
        // SAFETY: `start` は `bytes` バイトの書ける場所で、4 バイトの境目にそろう。大きさが 0 のうちは NULL で、要る大きさだけが返る
        let status = unsafe {
            GetExtendedTcpTable(start, &raw mut bytes, 0, u32::from(AF_INET), TCP_TABLE_OWNER_PID_LISTENER, 0)
        };
        match status {
            NO_ERROR if !table.is_empty() => return Some(table),
            NO_ERROR | ERROR_INSUFFICIENT_BUFFER => {
                table.resize(bytes as usize / size_of::<u32>() + SPARE, 0);
            }
            _ => return None,
        }
    }
    None
}

pub(crate) fn fill_random(bytes: &mut [u8]) -> io::Result<()> {
    let len = u32::try_from(bytes.len()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    // SAFETY: `bytes` は `len` バイトの書ける場所。乱数の元は、OS の標準のものを使う
    let status =
        unsafe { BCryptGenRandom(null_mut(), bytes.as_mut_ptr(), len, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if status == 0 { Ok(()) } else { Err(io::Error::other(format!("no random numbers ({status:#x})"))) }
}

pub(crate) fn thread_time() -> Option<Duration> {
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let [mut begun, mut ended, mut kernel, mut user] = [zero; 4];
    // SAFETY: 自分のスレッドを指す決まった値と、呼び出しの間生きている 4 つの置き場所。
    let done = unsafe { GetThreadTimes(GetCurrentThread(), &mut begun, &mut ended, &mut kernel, &mut user) };
    // 100 ナノ秒が 1
    let all = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) * 100;
    (done != 0).then(|| Duration::from_nanos(all(kernel) + all(user)))
}

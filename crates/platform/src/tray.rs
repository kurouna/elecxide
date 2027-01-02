//! 通知領域のアイコンと、ウィンドウの出し入れ。
//!
//! 知らせを受けるのは、アイコンのためだけの見えないウィンドウ。本文のウィンドウに受けさせると、メニューを出すだけで本文が手前に
//! 出て、隠れた本文に打鍵が入る。`on_ime_change` と同じく、OS に預けるのは番号だけにする。

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use raw_window_handle::HasWindowHandle;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO,
    NIIF_RESPECT_QUIET_TIME, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETFOCUS, NIM_SETVERSION, NIN_SELECT,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, RemoveWindowSubclass, SetWindowSubclass, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, AppendMenuW, ChangeWindowMessageFilterEx, CreatePopupMenu, CreateWindowExW,
    DestroyMenu, DestroyWindow, FindWindowExW, GetSystemMetrics, GetWindowThreadProcessId, HICON,
    IDI_APPLICATION, IMAGE_ICON, IsIconic, IsWindowVisible, LR_SHARED, LoadIconW, LoadImageW, MF_SEPARATOR,
    MF_STRING, MSGFLT_ALLOW, PostMessageW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON,
    SMTO_ABORTIFHUNG, SW_HIDE, SW_RESTORE, SW_SHOW, SendMessageTimeoutW, SetForegroundWindow,
    SetMenuDefaultItem, ShowWindow, ShowWindowAsync, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenu, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_NCDESTROY, WM_NULL, WM_QUERYENDSESSION, WM_USER,
    WS_POPUP,
};

use crate::os::{guard, hwnd};
use crate::{TrayEvent, TrayText};

pub const HAS_TRAY: bool = true;

/// アイコンの知らせに付ける番号。
const TOLD: u32 = WM_APP + 1;
/// 後から起こした自分が、隠れているウィンドウを出すように頼む番号。
const SUMMONED: u32 = WM_APP + 2;
/// 頼みに応えるのを待つ時間。
const SUMMON_TIMEOUT: Duration = Duration::from_secs(3);
/// 見張りの番号。`WATCH` はアイコンのウィンドウ、`HOLD` は本文のウィンドウに付ける。
const WATCH: usize = 1;
const HOLD: usize = 2;
/// 実行ファイルに入れたアイコンの番号。
const ICON: usize = 1;
/// 鍵盤で選んだときと、知らせを押したとき。`windows-sys` には無い。
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const NIN_BALLOONUSERCLICK: u32 = WM_USER + 5;
const SHOW: i32 = 1;
const QUIT: i32 = 2;

/// 通知領域のアイコン。手放すと消える。
#[derive(Debug)]
pub struct Tray(HWND);

struct Owner {
    /// 本文のウィンドウ。
    main: HWND,
    text: TrayText,
    notify: Box<dyn Fn(TrayEvent)>,
    /// アイコンが出ているか。
    is_shown: Cell<bool>,
    /// 本文のウィンドウを隠したか。起動の途中でまだ見えないものとは違う。
    is_hidden: Cell<bool>,
}

thread_local! {
    static OWNERS: RefCell<HashMap<usize, Rc<Owner>>> = RefCell::default();
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// 同じ設定のフォルダで動いているものを、見つけるための題。
fn title(config: &Path) -> Vec<u16> {
    wide(&format!("{} tray {}", crate::APP_NAME, config.to_string_lossy().to_lowercase()))
}

impl Tray {
    /// アイコンを出す。まだ出せない間も、出せるようになるのを待つ。`config` は、設定のフォルダ。
    ///
    /// メッセージの途中で呼ぶので、`notify` は知らせを置くだけにする。呼ぶときには、本文はもう見えている。
    pub fn new(
        main: &impl HasWindowHandle,
        text: TrayText,
        config: &Path,
        notify: impl Fn(TrayEvent) + 'static,
    ) -> Option<Self> {
        let main = hwnd(main)?;
        // 起き直ったことの知らせは、いちばん外のウィンドウにしか届かない
        // SAFETY: OS の持つクラスで、名前は NUL で終わる。ほかの引数は無くてよい。
        let own = unsafe {
            let (class, title) = (wide("STATIC"), title(config));
            let none = null_mut();
            CreateWindowExW(0, class.as_ptr(), title.as_ptr(), WS_POPUP, 0, 0, 0, 0, none, none, none, null())
        };
        if own.is_null() {
            return None;
        }
        let (is_shown, is_hidden) = Default::default();
        let owner = Owner { main, text, notify: Box::new(notify), is_shown, is_hidden };
        OWNERS.with_borrow_mut(|all| all.insert(own as usize, Rc::new(owner)));
        // ここから先でやめても、手放せば片付く
        let tray = Self(own);
        // SAFETY: `watch` は渡した数を使わず、ウィンドウが消えるときに外す。
        if unsafe { SetWindowSubclass(own, Some(watch), WATCH, 0) } == 0 {
            return None;
        }
        // 管理者として動いていても、ふつうの権限のエクスプローラーと、後から起こした自分の声は聞く
        for message in restarted().into_iter().chain([SUMMONED]) {
            // SAFETY: 今作ったウィンドウ。結果の置き場所は無くてよい。
            unsafe { ChangeWindowMessageFilterEx(own, message, MSGFLT_ALLOW, null_mut()) };
        }
        tray.is_shown();
        Some(tray)
    }

    /// アイコンが出ているか。出ていなければ、もう 1 度出してみる。
    pub fn is_shown(&self) -> bool {
        owner(self.0).is_some_and(|owner| {
            if !owner.is_shown.get() {
                owner.is_shown.set(add(self.0, &owner.text));
            }
            owner.is_shown.get()
        })
    }

    /// 本文のウィンドウを、タスクバーからも消す。
    pub fn hide_window(&self) {
        let Some(owner) = owner(self.0) else { return };
        owner.is_hidden.set(true);
        // その場で隠すと、隠れたことの知らせが、UI の働いている途中に届いて捨てられる
        // SAFETY: もう消えたウィンドウなら、失敗するだけ。
        unsafe { ShowWindowAsync(owner.main, SW_HIDE) };
    }

    /// アイコンのそばに知らせを出す。
    pub fn tell(&self, title: &str, message: &str) {
        let mut data = data(self.0);
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO | NIIF_RESPECT_QUIET_TIME;
        put(&mut data.szInfoTitle, title);
        put(&mut data.szInfo, message);
        // SAFETY: `data` は呼び出しの間だけ読まれる。
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: `data` は呼び出しの間だけ読まれる。ウィンドウは、このスレッドで作ったもの。
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &data(self.0));
            DestroyWindow(self.0);
        }
        // 見張りを付けられなかったとき
        forget(self.0);
    }
}

fn owner(own: HWND) -> Option<Rc<Owner>> {
    // 呼んでいる間に手放されてもよいように、写しを渡す
    OWNERS.with_borrow(|all| all.get(&(own as usize)).cloned())
}

fn forget(own: HWND) {
    let old = OWNERS.with_borrow_mut(|all| all.remove(&(own as usize)));
    // 片付けがまたここを呼んでも、もう借りていない
    drop(old);
}

fn data(own: HWND) -> NOTIFYICONDATAW {
    // SAFETY: 数だけの構造体で、0 で始めてよい。
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = own;
    data.uID = 1;
    data
}

/// 入る分だけを、NUL で終わる形で入れる。
fn put(place: &mut [u16], text: &str) {
    let room = place.len() - 1;
    let mut length = 0;
    for c in text.chars() {
        let mut units = [0; 2];
        let units = c.encode_utf16(&mut units);
        if length + units.len() > room {
            break;
        }
        place[length..length + units.len()].copy_from_slice(units);
        length += units.len();
    }
    place[length] = 0;
}

fn add(own: HWND, text: &TrayText) -> bool {
    let mut data = data(own);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    data.uCallbackMessage = TOLD;
    data.hIcon = icon();
    put(&mut data.szTip, text.name);
    data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    // SAFETY: `data` は呼び出しの間だけ読まれる。
    unsafe {
        // 失敗と言われても、出ていることがある。残っていると、もう足せない
        Shell_NotifyIconW(NIM_DELETE, &data);
        Shell_NotifyIconW(NIM_ADD, &data) != 0 && Shell_NotifyIconW(NIM_SETVERSION, &data) != 0
    }
}

/// 自分のアイコン。入っていない実行ファイル (試験) なら、OS の標準のもの。
fn icon() -> HICON {
    // SAFETY: 番号で引く名前は読まれない。共有のアイコンなので、片付けは要らない。
    unsafe {
        let (width, height) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
        let module = GetModuleHandleW(null());
        let own = LoadImageW(module, ICON as *const u16, IMAGE_ICON, width, height, LR_SHARED);
        if own.is_null() { LoadIconW(null_mut(), IDI_APPLICATION) } else { own }
    }
}

/// エクスプローラーが起き直ったときと、画面の倍率が変わったときに届く番号。もらえなければ `None`。0 は、何でもないメッセージの番号でもある。
fn restarted() -> Option<u32> {
    static NUMBER: OnceLock<Option<u32>> = OnceLock::new();
    *NUMBER.get_or_init(|| {
        let name = wide("TaskbarCreated");
        // SAFETY: 名前は NUL で終わり、呼び出しの間だけ読まれる。同じ名前には、いつも同じ番号が返る。
        Some(unsafe { RegisterWindowMessageW(name.as_ptr()) }).filter(|number| *number != 0)
    })
}

/// SAFETY: `Tray::new` が登録したものだけが、OS から呼ばれる。
unsafe extern "system" fn watch(
    own: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    match message {
        TOLD => {
            guard(|| told(own, w, l));
            return 0;
        }
        SUMMONED => {
            let mut is_answered = 0;
            guard(|| is_answered = summoned(own));
            return is_answered;
        }
        // すべてのウィンドウを閉じて回る道具がある。壊れると、隠れた本文を出す方法が無くなる
        WM_CLOSE => return 0,
        message if Some(message) == restarted() => guard(|| put_again(own)),
        WM_NCDESTROY => {
            // SAFETY: ウィンドウの最後のメッセージで、この後は呼ばれない。
            unsafe { RemoveWindowSubclass(own, Some(watch), id) };
            guard(|| forget(own));
        }
        _ => {}
    }
    // SAFETY: 引数はそのまま次へ渡す。
    unsafe { DefSubclassProc(own, message, w, l) }
}

/// アイコンにしたことに応える。
fn told(own: HWND, w: WPARAM, l: LPARAM) {
    let Some(owner) = owner(own) else { return };
    let event = match (l & 0xffff) as u32 {
        NIN_SELECT | NIN_KEYSELECT | NIN_BALLOONUSERCLICK => Some(TrayEvent::Show),
        // 鍵盤から出したときも、アイコンの所を知らせてくる
        WM_CONTEXTMENU => choose(own, (w as i16).into(), ((w >> 16) as i16).into(), &owner.text),
        _ => None,
    };
    if let Some(event) = event {
        owner.answer(event);
    }
}

/// 隠れていれば、出す。見えているなら 0 を返し、頼んだ側が自分のウィンドウを開く。
fn summoned(own: HWND) -> LRESULT {
    // SAFETY: 消えたウィンドウなら、見えていないと答える。
    let hidden = owner(own).filter(|o| o.is_hidden.get() && unsafe { IsWindowVisible(o.main) } == 0);
    hidden.map_or(0, |owner| {
        owner.answer(TrayEvent::Show);
        1
    })
}

/// 消えたアイコンか、大きさの合わなくなったアイコンを出し直す。
fn put_again(own: HWND) {
    let Some(owner) = owner(own) else { return };
    owner.is_shown.set(add(own, &owner.text));
    if !owner.is_shown.get() {
        // 隠れたままでは、もう出す方法が無い
        summoned(own);
    }
}

impl Owner {
    fn answer(&self, event: TrayEvent) {
        // 終えるときも、保存するかを尋ねることがある。UI の中から出すと、出したことの知らせを UI が受け取れない
        self.is_hidden.set(false);
        show(self.main);
        (self.notify)(event);
    }
}

/// メニューを出し、選んだものを返す。
fn choose(own: HWND, x: i32, y: i32, text: &TrayText) -> Option<TrayEvent> {
    let (show, quit) = (wide(text.show), wide(text.quit));
    // SAFETY: メニューはこの中で作って片付ける。文字は NUL で終わり、呼び出しの間だけ読まれる。
    let chosen = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        AppendMenuW(menu, MF_STRING, SHOW as usize, show.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, QUIT as usize, quit.as_ptr());
        SetMenuDefaultItem(menu, SHOW as u32, 0);
        // 手前のウィンドウでないと、ほかの所を押してもメニューが閉じない。後の空の知らせも、同じ理由で要る
        SetForegroundWindow(own);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu, flags, x, y, 0, own, null());
        PostMessageW(own, WM_NULL, 0, 0);
        DestroyMenu(menu);
        chosen
    };
    match chosen {
        SHOW => Some(TrayEvent::Show),
        QUIT => Some(TrayEvent::Quit),
        _ => {
            // SAFETY: `data` は呼び出しの間だけ読まれる。
            unsafe { Shell_NotifyIconW(NIM_SETFOCUS, &data(own)) };
            None
        }
    }
}

/// 同じ設定のフォルダで動いていて、隠れているものがあれば、出させる。出したら真。
pub fn summon(config: &Path) -> bool {
    let (class, title) = (wide("STATIC"), title(config));
    // 尋ねている間に消えても続けられるように、先に集める
    let mut all: Vec<HWND> = Vec::new();
    loop {
        let last = all.last().copied().unwrap_or(null_mut());
        // SAFETY: 名前は NUL で終わり、呼び出しの間だけ読まれる。
        let next = unsafe { FindWindowExW(null_mut(), last, class.as_ptr(), title.as_ptr()) };
        // 重なりの順が変わると、同じものに戻ることがある
        if next.is_null() || all.contains(&next) {
            break;
        }
        all.push(next);
    }
    let deadline = Instant::now() + SUMMON_TIMEOUT;
    // いくつも動いていることがあるので、隠れているものに当たるまで尋ねる
    all.iter().enumerate().any(|(at, &own)| {
        // 応えの遅いものがあっても、残りに尋ねられるように、時間を分ける
        let left = deadline.saturating_duration_since(Instant::now()).as_millis() as usize;
        let left = (left / (all.len() - at)).max(1) as u32;
        // SAFETY: もう消えたウィンドウなら、失敗するだけ。数は、呼び出しの間だけ書かれる。
        unsafe {
            let (mut process, mut is_answered) = (0, 0);
            GetWindowThreadProcessId(own, &raw mut process);
            // 手前に出る権利は、今起こされたこちらにある
            AllowSetForegroundWindow(process);
            let is_sent =
                SendMessageTimeoutW(own, SUMMONED, 0, 0, SMTO_ABORTIFHUNG, left, &raw mut is_answered);
            is_sent != 0 && is_answered == 1
        }
    })
}

/// 隠したウィンドウや最小化したウィンドウを、元の大きさで手前に出す。
fn show(hwnd: HWND) {
    // SAFETY: もう消えたウィンドウなら、失敗するだけ。
    unsafe {
        ShowWindow(hwnd, if IsIconic(hwnd) != 0 { SW_RESTORE } else { SW_SHOW });
        SetForegroundWindow(hwnd);
    }
}

/// `reason` がある間は、サインアウトやシャットダウンを断り、ウィンドウを出して使う人に見せる。
pub fn hold_shutdown(window: &impl HasWindowHandle, reason: Option<&str>) {
    let Some(hwnd) = hwnd(window) else { return };
    // SAFETY: `hwnd` は生きているウィンドウ。文字は NUL で終わり、OS が写しを取る。`hold` は渡した数を使わない。
    unsafe {
        match reason {
            Some(reason) => {
                SetWindowSubclass(hwnd, Some(hold), HOLD, 0);
                ShutdownBlockReasonCreate(hwnd, wide(reason).as_ptr());
            }
            None => {
                ShutdownBlockReasonDestroy(hwnd);
                RemoveWindowSubclass(hwnd, Some(hold), HOLD);
            }
        }
    }
}

/// SAFETY: `hold_shutdown` が登録したものだけが、OS から呼ばれる。
unsafe extern "system" fn hold(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    match message {
        WM_QUERYENDSESSION => {
            // 見えるウィンドウの無いものは、断っても終わらされる
            show(hwnd);
            return 0;
        }
        // SAFETY: ウィンドウの最後のメッセージで、この後は呼ばれない。
        WM_NCDESTROY => _ = unsafe { RemoveWindowSubclass(hwnd, Some(hold), id) },
        _ => {}
    }
    // SAFETY: 引数はそのまま次へ渡す。
    unsafe { DefSubclassProc(hwnd, message, w, l) }
}

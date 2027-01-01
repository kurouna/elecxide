//! 試験のための、見えない画面。そこで本物のプログラムを起こし、打鍵を届け、描いたものを写す。
//!
//! 使う人の画面にも、打っている先にも触れないので、作業の横で走らせてよい。クリップボードだけは使う人のものと
//! 同じなので、使わない設定で起こす。
//! 配るものには入らない (`stage` を付けて組んだときだけ)。

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT, WAIT_OBJECT_0};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
};
use windows_sys::Win32::Storage::Xps::PrintWindow;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_BASIC_PROCESS_ID_LIST,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicAccountingInformation, JobObjectBasicProcessIdList,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
};
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, CreateDesktopW, HDESK, SetThreadDesktop,
};
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, CREATE_SUSPENDED, CreateProcessW, GetCurrentThreadId, GetExitCodeProcess, OpenProcess,
    OpenThread, PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, ResumeThread,
    STARTUPINFOW, THREAD_SYNCHRONIZE, TerminateProcess, WaitForSingleObject,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MAPVK_VK_TO_VSC, MapVirtualKeyW, SetKeyboardState, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_ESCAPE,
    VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_MENU, VK_RETURN, VK_RIGHT, VK_RMENU, VK_SHIFT, VK_SPACE,
    VK_TAB, VK_UP, VkKeyScanW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetClientRect, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, HICON, ICON_SMALL, IDCANCEL, IDI_APPLICATION, IDI_ERROR, IsIconic, IsWindow,
    IsWindowVisible, LoadIconW, PW_RENDERFULLCONTENT, PostMessageW, SMTO_ABORTIFHUNG, SW_SHOWNORMAL,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SendMessageTimeoutW, SetWindowPos, WM_CLOSE, WM_COMMAND,
    WM_GETICON, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
    WM_QUERYENDSESSION, WM_SETICON, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

const ALL: u32 = 0x1000_0000; // GENERIC_ALL
const LEFT_DOWN: usize = 1; // MK_LBUTTON
/// 届くか現れるかを見に行く間隔。
const POLL: Duration = Duration::from_millis(5);
/// 打鍵や取り消しが届くのを待つ、いちばん長い間。
const LIMIT: Duration = Duration::from_secs(20);

fn wide(s: impl Into<OsString>) -> Vec<u16> {
    s.into().encode_wide().chain([0]).collect()
}

fn check(ok: bool) -> io::Result<()> {
    if ok { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// 見えない画面。作ったスレッドは、ここで働く。
pub struct Stage {
    desktop: HDESK,
    name: String,
}

impl Stage {
    /// ウィンドウを作ったことのないスレッドで呼ぶ。
    pub fn new(name: &str) -> io::Result<Self> {
        let name = format!("elecxide-{}-{name}", std::process::id());
        // SAFETY: 名前は NUL で終わり、ほかの引数は無くてよい。
        let desktop = unsafe { CreateDesktopW(wide(&name).as_ptr(), null(), null_mut(), 0, ALL, null()) };
        check(!desktop.is_null())?;
        let stage = Self { desktop, name };
        // SAFETY: 今作った、生きているハンドル。
        check(unsafe { SetThreadDesktop(desktop) } != 0)?;
        Ok(stage)
    }

    /// この画面でプログラムを起こし、ウィンドウが出るまで待つ。
    pub fn start(&self, program: &Path, args: &[&Path], limit: Duration) -> io::Result<Actor> {
        let quoted = std::iter::once(&program).chain(args).map(|arg| format!("\"{}\"", arg.display()));
        let mut line = wide(quoted.collect::<Vec<_>>().join(" "));
        let mut desktop = wide(&self.name);
        let start = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: desktop.as_mut_ptr(),
            wShowWindow: SW_SHOWNORMAL as u16,
            ..Default::default()
        };
        let mut made = PROCESS_INFORMATION::default();
        // SAFETY: 名前も権限も指定しない。失敗すれば NULL が返る。
        let job = unsafe { CreateJobObjectW(null(), null()) };
        check(!job.is_null())?;
        // SAFETY: 今作ったもので、ほかに持ち主はいない。
        let job = unsafe { OwnedHandle::from_raw_handle(job) };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: 文字列は NUL で終わり、構造体は種類に合い、どれも呼び出しの間は生きている。
        unsafe {
            check(
                SetInformationJobObject(
                    job.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of_val(&limits) as u32,
                ) != 0,
            )?;
            let (none, dir) = (null(), null());
            check(
                CreateProcessW(
                    none,
                    line.as_mut_ptr(),
                    null(),
                    null(),
                    0,
                    CREATE_SUSPENDED,
                    null(),
                    dir,
                    &raw const start,
                    &raw mut made,
                ) != 0,
            )?;
        }
        // SAFETY: 今できたもので、ほかに持ち主はいない。
        let (process, thread) = unsafe {
            (OwnedHandle::from_raw_handle(made.hProcess), OwnedHandle::from_raw_handle(made.hThread))
        };
        // SAFETY: どれも、手放すまで生きているハンドル。
        unsafe {
            // 動き出す前に入れるので、孫も漏れない
            check(AssignProcessToJobObject(job.as_raw_handle(), process.as_raw_handle()) != 0)?;
            ResumeThread(thread.as_raw_handle());
        }
        let mut actor = Actor { job, process, id: made.dwProcessId, window: null_mut(), turn: 0 };
        let deadline = Instant::now() + limit;
        while actor.window.is_null() {
            if let Some(code) = actor.ended() {
                return Err(io::Error::other(format!("ウィンドウを出さずに終わった ({code})")));
            }
            check(Instant::now() < deadline)
                .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "ウィンドウが出ない"))?;
            std::thread::sleep(POLL);
            actor.window = window_of(actor.id, false);
        }
        Ok(actor)
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // SAFETY: 作ったものを 1 度だけ閉じる。使っているスレッドがあれば、それが終わるまで残る。
        unsafe { CloseDesktop(self.desktop) };
    }
}

/// 見えない画面で動いているプログラム。手放すと、起こしたものごと止める。
pub struct Actor {
    job: OwnedHandle,
    process: OwnedHandle,
    id: u32,
    window: HWND,
    /// 届いたかを確かめる印を、交互に変える。
    turn: usize,
}

/// 写したもの。`0x00RRGGBB` が、上の行から並ぶ。
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
}

/// 知らせに付ける、ポインタの場所。負の数 (窓の外) の符号が、もう片方に混ざらないようにする。
fn place(x: i16, y: i16) -> isize {
    isize::from(x) & 0xffff | isize::from(y) << 16
}

impl Actor {
    pub fn title(&self) -> String {
        let mut text = [0; 512];
        // SAFETY: 渡した長さまでしか書かれない。
        let len = unsafe { GetWindowTextW(self.window, text.as_mut_ptr(), text.len() as i32) };
        String::from_utf16_lossy(&text[..usize::try_from(len).unwrap_or(0)])
    }

    /// 空白で区切った打鍵を順に届ける。`C-` `M-` `S-` を前に付ける。どれも、受け取られるまで待つ。
    pub fn press(&mut self, keys: &str) -> io::Result<()> {
        // SAFETY: ポインタを渡さない。
        let (mine, theirs) =
            unsafe { (GetCurrentThreadId(), GetWindowThreadProcessId(self.window, null_mut())) };
        // 修飾キーは、押しているかを尋ねて読まれる。同じ表を見るように、つないでから書く
        // SAFETY: 番号だけを渡す。
        check(unsafe { AttachThreadInput(mine, theirs, 1) } != 0)?;
        let done = keys.split_whitespace().try_for_each(|key| self.press_one(key));
        // SAFETY: 番号だけを渡す。
        unsafe { AttachThreadInput(mine, theirs, 0) };
        done
    }

    /// 文字をそのまま打つ。
    pub fn type_text(&mut self, text: &str) -> io::Result<()> {
        let keys = text.chars().map(|c| if c == ' ' { "Space".into() } else { c.to_string() });
        self.press(&keys.collect::<Vec<_>>().join(" "))
    }

    /// ポインタを、中身の左上から数えた画素のまわりで動かす。本物のポインタは動かさない。
    /// 本物は窓の外にあるので、読み終えると、OS がすぐに「出て行った」と知らせる。その前に描かせるため、続けて送る。
    pub fn point(&mut self, x: i16, y: i16) -> io::Result<()> {
        const MOVES: i16 = 200;
        for n in 0..MOVES {
            // 同じ所への動きは、動きと見なされない
            let at = place(x + n % 2, y);
            // SAFETY: ポインタを渡さない。
            check(unsafe { PostMessageW(self.window, WM_MOUSEMOVE, 0, at) } != 0)?;
        }
        Ok(())
    }

    /// `look` の間、ポインタを動かし続け、そのたびに描かせる。
    ///
    /// 本物は窓の外にあるので、OS は動くたびに「出て行った」と知らせる。窓は用が無くなってから描くので、`point` だけでは、
    /// 描く頃にはもう出て行っている。
    pub fn while_pointing<T>(&self, x: i16, y: i16, look: impl FnOnce() -> T) -> T {
        const PATIENCE: u32 = 1000;
        let (window, is_done) = (self.window as usize, AtomicBool::new(false));
        std::thread::scope(|scope| {
            scope.spawn(|| {
                // 同じ所への動きは、動きと見なされない
                for n in (0..2).cycle().take_while(|_| !is_done.load(Ordering::Relaxed)) {
                    for (message, at) in [(WM_MOUSEMOVE, place(x + n, y)), (WM_PAINT, 0)] {
                        // SAFETY: ポインタを渡さない。届かなければ、次のものが届く。
                        unsafe {
                            let window = window as HWND;
                            SendMessageTimeoutW(
                                window,
                                message,
                                0,
                                at,
                                SMTO_ABORTIFHUNG,
                                PATIENCE,
                                null_mut(),
                            )
                        };
                    }
                }
            });
            // `look` が落ちても、動かすのをやめる
            let seen = std::panic::catch_unwind(AssertUnwindSafe(look));
            is_done.store(true, Ordering::Relaxed);
            seen.unwrap_or_else(|why| std::panic::resume_unwind(why))
        })
    }

    /// 中身の左上から数えた画素を、左ボタンで 1 度押す。本物のポインタは動かさない。
    pub fn click(&mut self, x: i16, y: i16) -> io::Result<()> {
        let at = place(x, y);
        // SAFETY: ポインタを渡さない。
        unsafe {
            check(PostMessageW(self.window, WM_LBUTTONDOWN, LEFT_DOWN, at) != 0)?;
            check(PostMessageW(self.window, WM_LBUTTONUP, 0, at) != 0)?;
        }
        self.until_read()
    }

    fn press_one(&mut self, key: &str) -> io::Result<()> {
        let (mut rest, mut state) = (key, [0u8; 256]);
        let mut hold = |keys: [u16; 2]| keys.iter().for_each(|k| state[usize::from(*k)] = 0x80);
        let mut is_alt = false;
        while let Some((modifier, after)) = rest.split_once('-').filter(|(_, after)| !after.is_empty()) {
            match modifier {
                "C" => hold([VK_CONTROL, VK_LCONTROL]),
                "S" => hold([VK_SHIFT, VK_LSHIFT]),
                "M" => {
                    hold([VK_MENU, VK_LMENU]);
                    is_alt = true;
                }
                _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, key)),
            }
            rest = after;
        }
        let code = match named(rest) {
            Some(code) => code,
            None => {
                let c = rest.encode_utf16().next().unwrap_or_default();
                // SAFETY: 文字だけを渡す。
                let found = unsafe { VkKeyScanW(c) };
                if found == -1 {
                    return Err(io::Error::new(io::ErrorKind::InvalidInput, key));
                }
                if found & 0x100 != 0 {
                    hold([VK_SHIFT, VK_LSHIFT]);
                }
                // `\` に AltGr (Ctrl と Alt) が要る配列がある
                if found & 0x600 == 0x600 {
                    hold([VK_CONTROL, VK_LCONTROL]);
                    hold([VK_MENU, VK_RMENU]);
                }
                (found & 0xff).cast_unsigned()
            }
        };
        let (down, up) = if is_alt { (WM_SYSKEYDOWN, WM_SYSKEYUP) } else { (WM_KEYDOWN, WM_KEYUP) };
        // SAFETY: 番号だけを渡す。
        let scan = unsafe { MapVirtualKeyW(code.into(), MAPVK_VK_TO_VSC) } as isize;
        let l = 1 | scan << 16 | isize::from(is_alt) << 29;
        // SAFETY: 表は 256 個。ほかは、ポインタを渡さない。
        unsafe {
            check(SetKeyboardState(state.as_ptr()) != 0)?;
            check(PostMessageW(self.window, down, code.into(), l) != 0)?;
            check(PostMessageW(self.window, up, code.into(), l | 0b11 << 30) != 0)?;
        }
        let done = self.until_read();
        // SAFETY: 表は 256 個。
        check(unsafe { SetKeyboardState([0; 256].as_ptr()) } != 0)?;
        done
    }

    /// 送ったものが、すべて読まれるまで待つ。後に並べた知らせの効き目が見えたら、前のものは読まれている。
    fn until_read(&mut self) -> io::Result<()> {
        self.turn += 1;
        let name = [IDI_APPLICATION, IDI_ERROR][self.turn % 2];
        // SAFETY: OS の持つアイコンで、消さなくてよい。
        let icon: HICON = unsafe { LoadIconW(null_mut(), name) };
        // SAFETY: ハンドルだけを渡す。
        check(unsafe { PostMessageW(self.window, WM_SETICON, ICON_SMALL as usize, icon as isize) } != 0)?;
        let deadline = Instant::now() + LIMIT;
        while Instant::now() < deadline {
            let mut now = 0;
            // SAFETY: 答えは `now` に書かれる。
            unsafe {
                SendMessageTimeoutW(
                    self.window,
                    WM_GETICON,
                    ICON_SMALL as usize,
                    0,
                    SMTO_ABORTIFHUNG,
                    1000,
                    &raw mut now,
                )
            };
            // SAFETY: ハンドルだけを渡す。無いものでもよい。
            if now == icon as usize || unsafe { IsWindow(self.window) } == 0 {
                return Ok(());
            }
            std::thread::sleep(POLL);
        }
        Err(io::Error::new(io::ErrorKind::TimedOut, "打鍵が読まれない"))
    }

    /// 中身の大きさではなく、枠を含めた大きさにする。
    pub fn resize(&mut self, width: i32, height: i32) -> io::Result<()> {
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: ポインタを渡さない。
        check(unsafe { SetWindowPos(self.window, null_mut(), 0, 0, width, height, flags) } != 0)
    }

    /// 枠を含めた大きさ。
    pub fn size(&self) -> io::Result<(i32, i32)> {
        let mut area = RECT::default();
        // SAFETY: 答えは `area` に書かれる。
        check(unsafe { GetWindowRect(self.window, &raw mut area) } != 0)?;
        Ok((area.right - area.left, area.bottom - area.top))
    }

    pub fn is_minimized(&self) -> bool {
        // SAFETY: ハンドルだけを渡す。
        unsafe { IsIconic(self.window) != 0 }
    }

    /// サインアウトやシャットダウンの前に OS が尋ねることに、終えてよいと答えるか。尋ねるだけで、終えはしない。
    pub fn may_shut_down(&self) -> io::Result<bool> {
        let mut answer = 0;
        // SAFETY: 答えは `answer` に書かれる。
        let is_answered = unsafe {
            SendMessageTimeoutW(
                self.window,
                WM_QUERYENDSESSION,
                0,
                0,
                SMTO_ABORTIFHUNG,
                LIMIT.as_millis() as u32,
                &raw mut answer,
            )
        };
        check(is_answered != 0)?;
        Ok(answer != 0)
    }

    /// 起こされたものを、落ちたときのように止める。この画面で起こしたもののほかには触れない。
    pub fn kill_children(&self) -> io::Result<usize> {
        #[repr(C)]
        struct Ids {
            head: JOBOBJECT_BASIC_PROCESS_ID_LIST,
            more: [usize; 63],
        }
        let empty = JOBOBJECT_BASIC_PROCESS_ID_LIST::default();
        let mut ids = Ids { head: empty, more: [0; 63] };
        check(
            // SAFETY: 種類に合った構造体と、後ろに続く分を含めた大きさ。
            unsafe {
                QueryInformationJobObject(
                    self.job.as_raw_handle(),
                    JobObjectBasicProcessIdList,
                    (&raw mut ids).cast(),
                    size_of_val(&ids) as u32,
                    null_mut(),
                )
            } != 0,
        )?;
        let all = ids.head.ProcessIdList.into_iter().chain(ids.more);
        let children =
            all.take(ids.head.NumberOfProcessIdsInList as usize).filter(|id| *id != self.id as usize);
        let mut killed = 0;
        for id in children {
            // SAFETY: 番号だけを渡す。無くなっていれば NULL が返る。
            let process =
                unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, 0, id as u32) };
            if process.is_null() {
                continue;
            }
            // SAFETY: 今もらった、自分だけのハンドル。
            let process = unsafe { OwnedHandle::from_raw_handle(process) };
            let mut is_ours = 0;
            // SAFETY: 手放すまで生きているハンドル。答えは `is_ours` に書かれる。番号は、終わったものから使い回される。
            unsafe {
                IsProcessInJob(process.as_raw_handle(), self.job.as_raw_handle(), &raw mut is_ours);
                // 一足先に終わっていれば、止められない
                killed += usize::from(is_ours != 0 && TerminateProcess(process.as_raw_handle(), 1) != 0);
            }
        }
        Ok(killed)
    }

    /// 閉じるボタンを押したのと同じ。
    pub fn close(&mut self) -> io::Result<()> {
        // SAFETY: ポインタを渡さない。
        check(unsafe { PostMessageW(self.window, WM_CLOSE, 0, 0) } != 0)
    }

    /// 重ねて出している OS の画面があれば、選ばずに閉じる。無ければ `false`。
    ///
    /// 画面のスレッドが終わるまで待つ。持ち主のウィンドウと、修飾キーの表を分け合っていて、終わるときに表が消える。
    /// 見えなくなっただけのときに打つと、Ctrl などが落ちる。
    pub fn close_dialog(&mut self) -> io::Result<bool> {
        let dialog = window_of(self.id, true);
        if dialog.is_null() {
            return Ok(false);
        }
        // SAFETY: 番号だけを渡す。
        let thread =
            unsafe { OpenThread(THREAD_SYNCHRONIZE, 0, GetWindowThreadProcessId(dialog, null_mut())) };
        if thread.is_null() {
            // 見つけてから今までに終わった
            return Ok(true);
        }
        // SAFETY: 今もらった、自分だけのハンドル。
        let thread = unsafe { OwnedHandle::from_raw_handle(thread) };
        let deadline = Instant::now() + LIMIT;
        while Instant::now() < deadline {
            // 出たばかりの画面は、取り消しを聞き流すことがある
            // SAFETY: 手放すまで生きているハンドルと、番号だけを渡す。
            unsafe {
                PostMessageW(dialog, WM_COMMAND, IDCANCEL as usize, 0);
                if WaitForSingleObject(thread.as_raw_handle(), POLL.as_millis() as u32) == WAIT_OBJECT_0 {
                    return Ok(true);
                }
            }
        }
        Err(io::Error::new(io::ErrorKind::TimedOut, "OS の画面が閉じない"))
    }

    /// 終わっていれば、終わったときの値。
    pub fn ended(&self) -> Option<u32> {
        let mut code = 0;
        // SAFETY: 手放すまで生きているハンドル。値は `code` に書かれる。
        unsafe {
            (WaitForSingleObject(self.process.as_raw_handle(), 0) == WAIT_OBJECT_0
                && GetExitCodeProcess(self.process.as_raw_handle(), &raw mut code) != 0)
                .then_some(code)
        }
    }

    /// 動いているものの数 (起こしたものも) と、これまでに使った CPU の時間。
    pub fn usage(&self) -> io::Result<(u32, Duration)> {
        let mut used = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        check(
            // SAFETY: 種類に合った構造体とその大きさ。
            unsafe {
                QueryInformationJobObject(
                    self.job.as_raw_handle(),
                    JobObjectBasicAccountingInformation,
                    (&raw mut used).cast(),
                    size_of_val(&used) as u32,
                    null_mut(),
                )
            } != 0,
        )?;
        let ticks = (used.TotalUserTime + used.TotalKernelTime).cast_unsigned();
        Ok((used.ActiveProcesses, Duration::from_nanos(ticks * 100)))
    }

    /// 今描いてあるもの。
    pub fn picture(&self) -> io::Result<Picture> {
        let mut area = RECT::default();
        // SAFETY: 作ったものは、ここで片付ける。書き込まれる長さは、渡した大きさまで。
        unsafe {
            check(GetClientRect(self.window, &raw mut area) != 0)?;
            let (width, height) = (area.right, area.bottom);
            let screen = GetDC(null_mut());
            let context = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            let old = SelectObject(context, bitmap);
            // 1 は、枠を除いた中身だけ
            let is_drawn = PrintWindow(self.window, context, 1 | PW_RENDERFULLCONTENT) != 0;
            SelectObject(context, old);
            let header = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // 負なら、上の行から並ぶ
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            };
            let mut info = BITMAPINFO { bmiHeader: header, ..Default::default() };
            let (width, height) = (width.max(0) as usize, height.max(0) as usize);
            let mut pixels = vec![0; width * height];
            let into = pixels.as_mut_ptr().cast();
            let rows = GetDIBits(context, bitmap, 0, height as u32, into, &raw mut info, DIB_RGB_COLORS);
            DeleteObject(bitmap);
            DeleteDC(context);
            ReleaseDC(null_mut(), screen);
            check(is_drawn && rows as usize == height)?;
            pixels.iter_mut().for_each(|p| *p &= 0x00ff_ffff);
            Ok(Picture { width, height, pixels })
        }
    }
}

fn named(key: &str) -> Option<u16> {
    Some(match key {
        "Enter" => VK_RETURN,
        "Escape" => VK_ESCAPE,
        "Tab" => VK_TAB,
        "Space" => VK_SPACE,
        "Backspace" => VK_BACK,
        "Delete" => VK_DELETE,
        "ArrowUp" => VK_UP,
        "ArrowDown" => VK_DOWN,
        "ArrowLeft" => VK_LEFT,
        "ArrowRight" => VK_RIGHT,
        _ => return None,
    })
}

/// そのプログラムの、見えているウィンドウ。無ければ NULL。`is_dialog` なら、OS の作る問いの画面。
fn window_of(process: u32, is_dialog: bool) -> HWND {
    struct Search {
        process: u32,
        is_dialog: bool,
        found: HWND,
    }
    unsafe extern "system" fn look(window: HWND, search: LPARAM) -> i32 {
        /// OS が、問いの画面に付ける名前。
        const DIALOG: &str = "#32770";
        // SAFETY: 下の呼び出しが渡したもの。呼び出しの間だけ使う。
        let search = unsafe { &mut *(search as *mut Search) };
        let (mut owner, mut class) = (0, [0; 64]);
        // SAFETY: 列挙された、生きているウィンドウ。渡した長さまでしか書かれない。
        let (len, is_shown) = unsafe {
            GetWindowThreadProcessId(window, &raw mut owner);
            let len = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
            // 名前の無いものは、IME の状態を見せる飾りなど
            (len, IsWindowVisible(window) != 0 && GetWindowTextLengthW(window) > 0)
        };
        let class = String::from_utf16_lossy(&class[..usize::try_from(len).unwrap_or(0)]);
        if owner == search.process && is_shown && (class == DIALOG) == search.is_dialog {
            search.found = window;
        }
        i32::from(search.found.is_null())
    }
    let mut search = Search { process, is_dialog, found: null_mut() };
    // SAFETY: 渡すものは、戻るまで生きている。このスレッドの画面のものだけが並ぶ。
    unsafe { EnumWindows(Some(look), (&raw mut search) as LPARAM) };
    search.found
}

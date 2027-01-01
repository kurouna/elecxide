use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};

use windows_sys::Win32::Globalization::GetOEMCP;
use windows_sys::Win32::System::Console::{
    AttachConsole, CTRL_C_EVENT, FreeConsole, GenerateConsoleCtrlEvent, SetConsoleCtrlHandler,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    TerminateJobObject,
};
use windows_sys::Win32::System::Threading::TerminateProcess;

use super::INTERRUPT;

/// 子の起こしたものは、口を引き継がない。子が終われば、読み終わる。
#[derive(Debug)]
pub(super) struct Listening;

pub(super) fn pipe() -> io::Result<(io::PipeReader, io::PipeWriter, Listening)> {
    let (mine, theirs) = io::pipe()?;
    Ok((mine, theirs, Listening))
}

/// 名前だけで呼べる種類。
pub(super) const EXTENSIONS: &[&str] = &["", ".exe", ".cmd", ".bat", ".com"];

/// 子プロセスに新しいコンソールを開かせない。
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn hide_console(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}

/// まとめるのは、起こした後。
pub(super) fn prepare(_command: &mut Command) {}

pub(super) struct Tree {
    /// 子と、子が起こしたものをまとめたもの。作れなければ、子だけを扱う。
    job: Option<OwnedHandle>,
    process: Option<OwnedHandle>,
    id: u32,
}

impl Tree {
    pub fn of(child: &Child) -> Self {
        // SAFETY: 名前も権限も指定しない。失敗すれば NULL が返る。
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        // SAFETY: 今作ったもので、ほかに持ち主はいない。
        let job = (!job.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(job) });
        // SAFETY: どちらのハンドルも、この間は生きている。
        let holds = |job: &OwnedHandle| unsafe {
            AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) != 0
        };
        // 入れられなければ、空の入れ物は持たない
        let job = job.filter(holds);
        Self { job, process: child.as_handle().try_clone_to_owned().ok(), id: child.id() }
    }

    pub fn tie(&self, is_tied: bool) {
        let Some(job) = &self.job else { return };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        if is_tied {
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        }
        // できなくても、`kill` は効く。編集器が落ちたときに、子が残るだけ
        // SAFETY: 渡すのは、種類に合った構造体とその大きさ。呼び出しの間だけ読まれる。
        unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )
        };
    }

    /// もう終わっていれば、することが無い。
    pub fn kill(&self) {
        if let Some(job) = &self.job {
            // SAFETY: 手放すまで生きているハンドル。
            unsafe { TerminateJobObject(job.as_raw_handle(), 1) };
        }
        if let Some(process) = &self.process {
            // SAFETY: 手放すまで生きているハンドル。番号と違って、別のプロセスを指すことは無い。
            unsafe { TerminateProcess(process.as_raw_handle(), 1) };
        }
    }

    /// 合図は、同じコンソールにいるものすべてに届く。自分がそこに入ると自分も終わりうるので、写しに送らせる。
    pub fn interrupt(&self, program: &Path) -> io::Result<()> {
        let sent = Command::new(program).arg(INTERRUPT).arg(self.id.to_string()).status()?;
        if sent.success() { Ok(()) } else { Err(io::Error::other("Cannot interrupt")) }
    }
}

/// 子のコンソールに `Ctrl+C` を送る。終わってよいプロセスだけが呼ぶ。
pub fn send_interrupt(id: u32) -> bool {
    // SAFETY: どれもポインタを受け取らない。自分のコンソールが無ければ、手放すのに失敗するだけ。
    unsafe {
        FreeConsole();
        AttachConsole(id) != 0
            && SetConsoleCtrlHandler(None, 1) != 0
            && GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0) != 0
    }
}

fn program() -> OsString {
    std::env::var_os("COMSPEC").filter(|s| !s.is_empty()).unwrap_or_else(|| "cmd.exe".into())
}

/// `line` をシェルに読ませる。
pub fn command_line(line: &str) -> Command {
    let mut command = Command::new(program());
    // 利用者の打った 1 行を、囲みごとそのまま渡す。`/s` が外側の囲みだけを外させる
    command.args(["/d", "/s", "/c"]).raw_arg(OsStr::new(&format!("\"{line}\"")));
    command
}

/// 名前だけで呼んだプログラムを、今のフォルダからは探さない。開いているファイルの隣に置かれた、同じ名前のものを動かさない。
pub fn ignore_current_dir(command: &mut Command) {
    command.env("NoDefaultCurrentDirectoryInExePath", "1");
}

/// 対話するシェル。打った行は、こちらで見せる。
pub fn shell() -> Command {
    // `Ctrl+C` を無視する設定は、子に受け継がれる。無視するよう頼まれて起動していても、子には届くようにする
    // SAFETY: ポインタを渡さない。
    unsafe { SetConsoleCtrlHandler(None, 0) };
    let mut command = Command::new(program());
    command.arg("/Q");
    command
}

/// 古いプログラムが、コンソールに書く文字コード。知らないものは、よく似たもので読む。
pub fn legacy_encoding() -> &'static str {
    typed_encoding().unwrap_or("windows-1252")
}

/// シェルが、打った行を読む文字コード。正しく書けるものを知らなければ `None` で、ASCII だけなら渡せる。
pub fn typed_encoding() -> Option<&'static str> {
    // SAFETY: 引数の無い問い合わせ。
    Some(match unsafe { GetOEMCP() } {
        932 => "shift_jis",
        936 => "gbk",
        949 => "euc-kr",
        950 => "big5",
        866 => "ibm866",
        874 => "windows-874",
        1258 => "windows-1258",
        65001 => "utf-8",
        _ => return None,
    })
}

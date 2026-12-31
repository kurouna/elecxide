use std::io;
use std::ptr::NonNull;

use windows_sys::Win32::Foundation::{GlobalFree, HGLOBAL};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable,
    OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

const TEXT: u32 = CF_UNICODETEXT as u32;

/// メモリを渡されなかったわけ。
///
/// 写したアプリが、頼まれても渡さないことがある。OS にとっては失敗でないので、「正しく終了しました」が返る。
fn nothing_given() -> io::Error {
    let reason = io::Error::last_os_error();
    if reason.raw_os_error() == Some(0) { io::Error::other("Nothing was handed over") } else { reason }
}

/// 開いている間だけ、ほかのアプリは触れない。
struct Opened;

impl Opened {
    fn new() -> io::Result<Self> {
        // SAFETY: ウィンドウは要らない。
        if unsafe { OpenClipboard(std::ptr::null_mut()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self)
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: このスレッドが開いている。
        unsafe { CloseClipboard() };
    }
}

/// 固定している間だけ、OS のメモリの中身に触れる。
struct Locked {
    memory: HGLOBAL,
    start: NonNull<u16>,
}

impl Locked {
    /// `memory` は、`Locked` より長く生きているもの。
    fn new(memory: HGLOBAL) -> io::Result<Self> {
        if memory.is_null() {
            // 渡した側の失敗。固定しようとすると、そのわけが消える
            return Err(nothing_given());
        }
        // SAFETY: 生きているメモリ。
        let start = NonNull::new(unsafe { GlobalLock(memory) }.cast());
        start.map(|start| Self { memory, start }).ok_or_else(io::Error::last_os_error)
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        // SAFETY: 作るときに 1 度固定した。
        unsafe { GlobalUnlock(self.memory) };
    }
}

/// OS に渡せるメモリ。渡すまでは、こちらが放す。
struct Memory(HGLOBAL);

impl Memory {
    fn new(units: &[u16]) -> io::Result<Self> {
        // SAFETY: 大きさは 0 でない。失敗すれば NULL が返り、固定できない。
        let memory = Self(unsafe { GlobalAlloc(GMEM_MOVEABLE, size_of_val(units)) });
        let to = Locked::new(memory.0)?;
        // SAFETY: `to` は `units` と同じ大きさで、重ならない。
        unsafe { to.start.as_ptr().copy_from_nonoverlapping(units.as_ptr(), units.len()) };
        drop(to);
        Ok(memory)
    }

    /// クリップボードに入れる。`Opened` がある間だけ呼ぶ。
    fn hand_over(self, format: u32) -> io::Result<()> {
        // SAFETY: 中身は形式に合い、固定していない。
        if unsafe { SetClipboardData(format, self.0) }.is_null() {
            return Err(io::Error::last_os_error());
        }
        // 受け取った OS が放す
        std::mem::forget(self);
        Ok(())
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        // SAFETY: OS に渡していない。NULL なら何もしない。
        unsafe { GlobalFree(self.0) };
    }
}

/// 中身が変わるたびに変わる番号。`None` なら、この読み書きは使えない。
pub fn clipboard_version() -> Option<u32> {
    // SAFETY: 引数は無い。
    Some(unsafe { GetClipboardSequenceNumber() })
}

/// 文字が無ければ `None`。
pub fn read_clipboard() -> io::Result<Option<String>> {
    let _opened = Opened::new()?;
    // 開いてから確かめる。その前だと、間に別のアプリが文字でないものを写す
    // SAFETY: 番号を渡すだけ。
    if unsafe { IsClipboardFormatAvailable(TEXT) } == 0 {
        return Ok(None);
    }
    // SAFETY: 開いている。返るメモリは OS のもので、閉じるまで生きている。
    let memory = unsafe { GetClipboardData(TEXT) };
    let from = Locked::new(memory)?;
    // SAFETY: 生きているメモリ。大きさが分からなければ 0 が返る。
    let size = unsafe { GlobalSize(memory) };
    if size == 0 {
        return Err(nothing_given());
    }
    // SAFETY: 固定している間、OS の言う大きさまで読める。
    let units = unsafe { std::slice::from_raw_parts(from.start.as_ptr(), size / size_of::<u16>()) };
    let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
    Ok(Some(String::from_utf16_lossy(&units[..end])))
}

/// 文字を入れ、入れた後の番号を返す。すぐに別のアプリが写していれば `None`。
///
/// 番号は閉じるときにも進む (OS がほかの形式を足す) ので、閉じてから読む。その間に別のアプリが写していないかは、
/// 一緒に入れた印が残っているかで分かる。
pub fn write_clipboard(text: &str) -> io::Result<Option<u32>> {
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let (text, mark) = (Memory::new(&units)?, Memory::new(&[0])?);
    let mark_format = mark_format()?;
    let opened = Opened::new()?;
    // SAFETY: 開いている。前の持ち主に知らせるので、その応答を待つことがある。
    if unsafe { EmptyClipboard() } == 0 {
        return Err(io::Error::last_os_error());
    }
    text.hand_over(TEXT)?;
    mark.hand_over(mark_format)?;
    drop(opened);
    let version = clipboard_version();
    // SAFETY: 番号を渡すだけ。
    let is_ours = unsafe { IsClipboardFormatAvailable(mark_format) } != 0;
    Ok(version.filter(|_| is_ours))
}

/// 自分が入れたことを示す形式。同じ名前なら、いつも同じ番号が返る。
fn mark_format() -> io::Result<u32> {
    let name: Vec<u16> = crate::APP_NAME.encode_utf16().chain([0]).collect();
    // SAFETY: 名前は NUL で終わり、呼び出しの間生きている。
    match unsafe { RegisterClipboardFormatW(name.as_ptr()) } {
        0 => Err(io::Error::last_os_error()),
        format => Ok(format),
    }
}

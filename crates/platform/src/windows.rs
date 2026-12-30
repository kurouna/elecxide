use std::fs::FileType;
use std::os::windows::fs::FileTypeExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
use windows_sys::Win32::UI::Input::Ime::{
    CANDIDATEFORM, CFS_EXCLUDE, HIMC, ImmGetContext, ImmGetOpenStatus, ImmReleaseContext,
    ImmSetCandidateWindow, ImmSetOpenStatus,
};

use crate::Area;

pub const HOME_VARIABLE: &str = "USERPROFILE";
pub const LINE_ENDING: &str = "\r\n";
pub const IGNORE_PATH_CASE: bool = true;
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

//! OS で違うことのすべて。どの OS にも同じ名前の関数を置き、無い機能は何もしない。
//!
//! OS を分ける `cfg` と `unsafe` は、このクレートの外に書かない。

use std::cell::Cell;
use std::ffi::OsString;
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::Command;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use constants::APP_NAME;
use constants::files::{BUSY_TRIES, BUSY_WAIT};

#[cfg(unix)]
mod unix;

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod os;
#[cfg(windows)]
#[path = "windows.rs"]
mod os;
#[cfg(not(any(windows, target_os = "macos")))]
#[path = "linux.rs"]
mod os;

mod clipboard;
pub mod listeners;
mod process;
#[cfg(all(windows, feature = "stage"))]
pub mod stage;
#[cfg(windows)]
mod tray;

pub use clipboard::{clipboard_version, read_clipboard, write_clipboard};
pub use process::{
    INTERRUPT, Listening, Tree, command_line, hide_console, ignore_current_dir, is_on_path, legacy_encoding,
    listen, send_interrupt, shell, typed_encoding,
};

pub use os::{
    FONTS, HAS_TRAY, IGNORE_PATH_CASE, KEYS, LINE_ENDING, Tray, WATCH_BLOCKS_RENAME, attract,
    color_title_bar, drop_composition, file_picker, hold_shutdown, ime_writes_japanese, is_dir_link,
    is_heard_only_by, is_minimized, move_settings, on_ime_change, request_redraw, set_composition_area,
    summon, toggle_ime,
};

/// 通知領域のアイコンと、そのメニューの文字。
#[derive(Clone, Copy, Debug)]
pub struct TrayText {
    pub name: &'static str,
    pub show: &'static str,
    pub quit: &'static str,
}

/// 通知領域のアイコンから頼まれたこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    Show,
    Quit,
}

/// 実行ファイルの名前の終わり。
pub const PROGRAM_SUFFIX: &str = std::env::consts::EXE_SUFFIX;

/// ウィンドウの中の長方形。物理ピクセル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// 使う人のフォルダ。分からなければ `None`。
///
/// 絶対パスでないものは使わない。今のフォルダから数えると、開いただけのよそのフォルダにあるものを、自分の設定として読む。
pub fn home_dir() -> Option<PathBuf> {
    std::env::home_dir().filter(|dir| dir.is_absolute())
}

/// 設定と、変換エンジンの学習を置くフォルダ。
pub fn config_dir() -> Option<PathBuf> {
    Some(os::config_root()?.join(APP_NAME))
}

/// 環境変数に書いてあるフォルダ。絶対パスでなければ、書いていないのと同じ。
#[cfg(not(target_os = "macos"))]
fn folder_named(variable: &str) -> Option<PathBuf> {
    std::env::var_os(variable).map(PathBuf::from).filter(|dir| dir.is_absolute())
}

/// 今のスレッドが、これまでに CPU を使った時間。待っていた間は増えない。
pub fn thread_time() -> Option<Duration> {
    os::thread_time()
}

/// ウィンドウを出せないときに、使う人に知らせる。読み終えるまで戻らないことがある。
pub fn alarm(message: &str) {
    eprintln!("{APP_NAME}: {message}");
    os::alarm(message);
}

/// OS のファイルの一覧やごみ箱が読める書き方。Windows では `/` と、頭の `\\?\` を読めない。
pub fn plain_path(path: &Path) -> PathBuf {
    path.components()
        .map(|part| match part {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::VerbatimDisk(disk) => format!("{}:", char::from(disk)).into(),
                Prefix::VerbatimUNC(host, share) => {
                    [r"\\".as_ref(), host, r"\".as_ref(), share].iter().copied().collect::<OsString>()
                }
                _ => prefix.as_os_str().to_owned(),
            },
            part => part.as_os_str().to_owned(),
        })
        .collect()
}

/// ただ 1 つのものを指しているか。`*` や `?` があると、合うものすべてを消す OS がある。
pub fn is_exact(path: &Path) -> bool {
    let path = plain_path(path);
    let is_plain = |part: Component<'_>| match part {
        Component::Normal(name) => os::is_literal(&name.to_string_lossy()),
        _ => true,
    };
    path.is_absolute()
        && path.file_name().is_some()
        && !path.to_string_lossy().contains(['*', '?', '\0'])
        && path.components().all(is_plain)
}

/// 起こして、終わりを待たない。終わったことは見届ける。見届けないと、終わった子が OS に残る。
fn leave(mut command: Command) -> io::Result<()> {
    let mut child = command.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// OS のファイルの一覧で見せる。
pub fn reveal(path: &Path) -> io::Result<()> {
    // `-` で始まる名前は、開く道具への指示として読まれることがある
    if !path.is_absolute() {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    leave(os::reveal_command(&plain_path(path)))
}

/// `new` の中身で `target` を置き換える。`target` は、もうあること。
///
/// 名前を付け替えるだけだと、`target` に付いていたもの (所有者、読み書きの権利、隠しの印、作った日時、代替データストリーム) が消える。
///
/// 試すたびに、その直前に `ready` を呼ぶ。待たされる間に、`target` が変わることがある。断られたら、そこでやめる。
pub fn replace_file(new: &Path, target: &Path, mut ready: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    // Windows の置き換えは何段かに分かれていて、同じ所で 2 つ重なると、途中のファイルを残す
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let is_refused = Cell::new(false);
    let mut in_turn = |put: fn(&Path, &Path) -> io::Result<()>| {
        let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        ready().inspect_err(|_| is_refused.set(true))?;
        put(new, target)
    };
    let by_name = |new: &Path, target: &Path| std::fs::rename(new, target);
    // 引き継げないファイルシステムもある。中身を保存できないより、印を失うほうがよい
    patiently(|| in_turn(os::replace_file)).or_else(|e| match os::is_busy(&e) {
        _ if is_refused.get() => Err(e),
        // もう十分に待った
        true => in_turn(by_name),
        false => patiently(|| in_turn(by_name)),
    })
}

/// 自分には書けないファイルか。フォルダに書ければ、そういうファイルも名前の付け替えで置き換わってしまう。
pub fn is_read_only(path: &Path, meta: &std::fs::Metadata) -> bool {
    meta.permissions().readonly() || !os::may_write(path)
}

/// 名前を付け替える。`target` があれば、置き換える。
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    patiently(|| std::fs::rename(from, to))
}

/// ウイルス対策や索引作りのプログラムがファイルをつかんでいる間は、少し待って試し直す。
///
/// 使う人には何も起きていないように見えるので、そのまま断ると、わけの分からない失敗になる。
pub fn patiently<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 1..BUSY_TRIES {
        match attempt() {
            Err(e) if os::is_busy(&e) => std::thread::sleep(BUSY_WAIT),
            done => return done,
        }
    }
    attempt()
}

/// 誰にも当てられない `N` バイト。合い言葉に使ってよい。
pub fn secret<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    os::fill_random(&mut bytes)?;
    Ok(bytes)
}

/// `secret` を 16 進の文字で書いたもの。長さは `N` の 2 倍。
pub fn secret_text<const N: usize>() -> io::Result<String> {
    Ok(secret::<N>()?.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// 自分だけが中を見られるフォルダを作る。もうあれば断る。
pub fn create_private_dir(path: &Path) -> io::Result<()> {
    os::create_private_dir(path)
}

/// ごみ箱に入れる。
pub fn trash(path: &Path) -> io::Result<()> {
    if is_exact(path) {
        os::trash(&plain_path(path))
    } else {
        Err(io::Error::from(io::ErrorKind::InvalidInput))
    }
}

/// HTML のファイルを標準のブラウザで開く命令。動かすのは `browse_file`。
pub fn browse_command(path: &Path) -> io::Result<Command> {
    // 相対パスや `-` で始まる名前は、ブラウザへの指示として読まれることがある
    if path.is_absolute() {
        os::browse_command(&plain_path(path))
    } else {
        Err(io::Error::from(io::ErrorKind::InvalidInput))
    }
}

/// 画面を出さずに PDF を作れるブラウザ (Edge、Chrome、Chromium)。標準のブラウザとは限らない。
///
/// `PATH` に相対パスがあっても、今のフォルダのプログラムは選ばない。
pub fn pdf_browser() -> Option<PathBuf> {
    os::pdf_browsers().into_iter().find(|program| program.is_absolute() && program.is_file())
}

pub fn browse_file(path: &Path) -> io::Result<()> {
    leave(browse_command(path)?)
}

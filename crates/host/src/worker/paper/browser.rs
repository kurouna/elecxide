//! ブラウザに、画面を出さずに PDF を作らせる。

use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;

use constants::paper::{KEPT, TIMEOUT};

use super::STOPPED;
use crate::disk::scratch::Scratch;
use crate::process::control::Control;
use crate::process::enter;
use crate::process::gather::{Finish, Limits, gather};

const PAGE: &str = "page.html";
const MADE: &str = "page.pdf";
/// 使う人のものとは別の、空の設定で動かす。使う人のブラウザが動いていても、頼みはこちらに届く。
const PROFILE: &str = "profile";

/// 使う人の名前でどこかへつながらず、動き始めの用事もしない。
const QUIETLY: &[&str] = &[
    "--headless",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-extensions",
    "--disable-sync",
    "--disable-component-update",
    "--disable-background-networking",
    // Edge は、空の設定でも Windows の使い手としてサインインしようとする
    "--disable-features=msImplicitSignin,msEdgeIdentity",
    // ページは何も指さないが、ブラウザが自分の用事でつなぐ先も無くしておく
    "--host-resolver-rules=MAP * ~NOTFOUND",
    // 管理者として起こされると、普通の権限で起こし直して自分は終わる。すると、できるのを待てない
    "--do-not-de-elevate",
    // 題と番号は、ページに書いてある。これを付けないと、ファイルの場所まで入る
    "--no-pdf-header-footer",
    "--generate-pdf-document-outline",
];

/// 見せる理由の長さ (文字)。
const REASON_CHARS: usize = 200;

pub fn pdf(browser: &Path, html: &str, control: &Control) -> Result<Vec<u8>, String> {
    let failed = |e: io::Error| format!("{}: {e}", browser.display());
    let scratch = Scratch::new(&std::env::temp_dir(), KEPT).map_err(|e| e.to_string())?;
    let dir = scratch.path();
    fs::write(dir.join(PAGE), html).map_err(|e| e.to_string())?;
    let given = |name: &str, path: &str| {
        let mut argument = std::ffi::OsString::from(name);
        argument.push(dir.join(path));
        argument
    };
    let mut command = Command::new(browser);
    command.args(QUIETLY).arg(given("--user-data-dir=", PROFILE)).arg(given("--print-to-pdf=", MADE));
    command.arg(dir.join(PAGE));
    enter(&mut command, dir).map_err(failed)?;
    let limits = Limits {
        time: Some(TIMEOUT),
        bytes: constants::shell::OUTPUT_MAX,
        ends_when_full: false,
        keeps_children: false,
    };
    let gathered = gather(command, None, true, &limits, control).map_err(failed)?;
    match gathered.finish {
        Finish::Stopped => return Err(STOPPED.into()),
        Finish::TimedOut => {
            return Err(format!("the browser did not finish in {} seconds", TIMEOUT.as_secs()));
        }
        Finish::Exited(_) | Finish::TooMuch => {}
    }
    // 終わり方の番号は当てにならない。できたものを見る
    match fs::read(dir.join(MADE)) {
        Ok(bytes) if bytes.starts_with(b"%PDF-") => Ok(bytes),
        _ => {
            let said = String::from_utf8_lossy(&gathered.errors);
            let last = said.lines().rev().map(str::trim).find(|line| !line.is_empty());
            let last = last.map(|line| format!(": {}", line.chars().take(REASON_CHARS).collect::<String>()));
            Err(format!("the browser made no PDF{}", last.unwrap_or_default()))
        }
    }
}

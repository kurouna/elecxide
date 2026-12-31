//! 本文を紙に出す。ページの組み立ては `paper` が決め、紙に割り付けるのはブラウザに任せる。

mod browser;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ::paper::{Body, Layout, Usage};
use constants::paper::KEPT;
use document::{Tools, illustrate};
use editor::{Page, SaveError, SaveGuard, SavedFile};

use crate::disk::files;
use crate::disk::scratch::Scratch;
use crate::process::control::Control;
use crate::worker::preview::{Read, figures, read};

const STOPPED: &str = "stopped";

/// `open` で標準のブラウザを開き、印刷の画面を出してもらう。返すのは、開いたページ。
pub fn print(
    page: &Page,
    tools: &Tools<'_>,
    open: impl FnOnce(&Path) -> io::Result<()>,
    control: &Control,
) -> Result<PathBuf, String> {
    let secret = platform::secret_text::<16>().map_err(|e| e.to_string())?;
    let html = html(page, Usage::Print { secret: &secret }, tools, control);
    if control.is_stopped() {
        return Err(STOPPED.into());
    }
    let shown = || {
        let scratch = Scratch::new(&std::env::temp_dir(), KEPT)?;
        let file = scratch.path().join("page.html");
        fs::write(&file, html)?;
        open(&file)?;
        // ブラウザがいつ読み終えるかは分からない
        scratch.keep();
        Ok(file)
    };
    shown().map_err(|e: io::Error| e.to_string())
}

/// PDF を作って `path` に書く。
pub fn export(
    page: &Page,
    layout: &Layout,
    (path, guard): (&Path, SaveGuard),
    tools: &Tools<'_>,
    browser: Option<&Path>,
    control: &Control,
) -> Result<SavedFile, SaveError> {
    // 作るには何秒か掛かる。書けないと分かっているなら、作る前に断る
    files::check(path, guard)?;
    let bytes = pdf(page, layout, tools, browser, control).map_err(SaveError::Other)?;
    if control.is_stopped() {
        return Err(SaveError::Other(STOPPED.into()));
    }
    // `put` でもう一度確かめる。作っている間にできたファイルを、黙って消さない
    files::put(path, guard, || Ok(bytes))
}

/// PDF の中身。`browser` は、画面を出さずに PDF を作れるもの。
pub fn pdf(
    page: &Page,
    layout: &Layout,
    tools: &Tools<'_>,
    browser: Option<&Path>,
    control: &Control,
) -> Result<Vec<u8>, String> {
    // 絵を描いてから、作れないと言われても困る
    let browser = browser.ok_or(
        "Edge, Chrome or Chromium is needed; print-buffer can save a PDF with any browser that offers it",
    )?;
    let html = html(page, Usage::Pdf(layout), tools, control);
    browser::pdf(browser, &html, control)
}

pub fn html(page: &Page, usage: Usage<'_>, tools: &Tools<'_>, control: &Control) -> String {
    let mut read = read(&page.manuscript, control);
    if let Read::Document(document) = &mut read {
        illustrate(document, &::paper::ink(), tools, &|| control.is_stopped());
    }
    let body = match &read {
        Read::Document(document) => Body::Document(document),
        Read::Plain(text) => Body::Plain(text),
    };
    let page = ::paper::Page { title: &page.title, body, tab_width: page.tab_width, usage };
    ::paper::html(&page, &figures::load)
}

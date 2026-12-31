//! 紙に出す。ブラウザの代わりに、決まったものを書くプログラムを起こす。

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use document::{Draw, Fault, Ink, Picture, Tools};
use editor::{Format, Manuscript, Page, SaveError, SaveGuard};
use host::process::control::Control;
use host::scratch::Scratch;
use host::worker::paper::{export, html, pdf, print};
use host::worker::preview::figures::Folder;
use paper::{Layout, Usage};

const HOUR: Duration = Duration::from_secs(3600);
const A4: Layout = Layout { width: 210., height: 297., margin: 15., has_header: true };

/// 図を描く代わりに、決まった絵を返す。
struct Pen;

impl Draw for Pen {
    fn knows(&self, language: &str) -> bool {
        language == "mermaid"
    }

    fn draw(&self, _: &str, _: &str, ink: &Ink) -> Result<Picture, Fault> {
        assert!(!ink.is_dark, "紙は白い");
        Picture::read(b"<svg width='30' height='20'/>").ok_or(Fault::Engine("no".into()))
    }
}

fn page(text: &str, format: Format, dir: Option<&Path>) -> Page {
    let manuscript = Manuscript::Text(text.into(), format);
    Page { manuscript, title: "a.md".into(), dir: dir.map(Path::to_owned), tab_width: 4 }
}

fn stand_in(dir: &Path, windows: &str, unix: &str) -> PathBuf {
    let script = if cfg!(windows) { format!("@{windows}\r\n") } else { format!("#!/bin/sh\n{unix}\n") };
    crate::preview::program(dir, "browser", &script)
}

fn made(browser: Option<&Path>, control: &Control) -> Result<Vec<u8>, String> {
    let tools = Tools { draw: &Pen, fetch: &Folder(None) };
    pdf(&page("a", Format::Text, None), &A4, &tools, browser, control)
}

#[test]
fn pictures_and_diagrams_are_written_into_the_page() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("a.svg"), "<svg width='30' height='20'/>").expect("write");
    let source = "![x](a.svg)\n\n```mermaid\ngraph LR\n```\n\n![y](http://a/b.png)\n\n```rust\nfn a\n```";
    let tools = Tools { draw: &Pen, fetch: &Folder(Some(dir.path())) };
    let page = page(source, Format::Markdown, Some(dir.path()));
    let html = html(&page, Usage::Pdf(&A4), &tools, &Control::default());
    assert_eq!(html.matches("src=\"data:image/svg+xml").count(), 2, "{html}");
    assert_eq!(html.matches("<img").count(), 2, "ネットワークの画像は、文字にする");
    assert!(html.contains("\">fn</span>"), "コードの色: {html}");
}

#[test]
fn what_the_browser_wrote_is_the_answer() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (windows, unix) = ("echo %%PDF-1.7> page.pdf", "printf '%%PDF-1.7' > page.pdf");
    let browser = stand_in(dir.path(), windows, unix);
    let bytes = made(Some(&browser), &Control::default()).expect("a PDF");
    assert!(bytes.starts_with(b"%PDF-1.7"));
}

#[test]
fn every_failure_has_a_reason() {
    let dir = tempfile::tempdir().expect("temp dir");
    let missing = made(None, &Control::default()).expect_err("no browser");
    assert!(missing.contains("print-buffer"), "{missing}");
    assert!(made(Some(&dir.path().join("none")), &Control::default()).is_err());
    let browser = stand_in(dir.path(), "echo no sandbox 1>&2", "echo no sandbox >&2");
    let reason = made(Some(&browser), &Control::default()).expect_err("no PDF");
    assert_eq!(reason, "the browser made no PDF: no sandbox");
    assert!(made(Some(&browser), &crate::stopped()).is_err());
}

/// 使う人の設定に触らず、画面も出さず、どこへもつながない。使ったフォルダは残さない。
#[test]
fn the_browser_is_asked_to_keep_to_itself() {
    let dir = tempfile::tempdir().expect("temp dir");
    let browser = stand_in(
        dir.path(),
        "echo %*> \"%~dp0told\"&echo %%PDF-1.7> page.pdf",
        "echo \"$@\" > \"$(dirname \"$0\")/told\"\nprintf '%%PDF-1.7' > page.pdf",
    );
    made(Some(&browser), &Control::default()).expect("a PDF");
    let told = std::fs::read_to_string(dir.path().join("told")).expect("arguments");
    for flag in
        ["--headless", "--no-pdf-header-footer", "--disable-sync", "--do-not-de-elevate", "MAP * ~NOTFOUND"]
    {
        assert!(told.contains(flag), "{flag}: {told}");
    }
    let from = told.find("--user-data-dir=").expect("a profile") + "--user-data-dir=".len();
    let to = from + told[from..].find("profile").expect("its own");
    let scratch = Path::new(&told[from..to]);
    assert!(scratch.starts_with(std::env::temp_dir()) && !scratch.exists(), "{scratch:?}");
}

/// できたものだけを書く。作っている間にできたファイルは、消さない。
#[test]
fn an_export_is_written_where_it_was_asked() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("a.pdf");
    let tools = Tools { draw: &Pen, fetch: &Folder(None) };
    let put = |browser: &Path, guard| {
        let page = page("a", Format::Text, None);
        export(&page, &A4, (&path, guard), &tools, Some(browser), &Control::default()).map(drop)
    };
    let makes = ("echo %%PDF-1.7> page.pdf", "printf '%%PDF-1.7' > page.pdf");
    let browser = stand_in(dir.path(), makes.0, makes.1);
    assert_eq!(put(&browser, SaveGuard::Absent), Ok(()));
    assert!(std::fs::read(&path).expect("read").starts_with(b"%PDF-"));
    assert_eq!(put(&browser, SaveGuard::Overwrite), Ok(()));

    std::fs::remove_file(&path).expect("remove");
    let windows = format!("echo mine> \"%~dp0a.pdf\"&{}", makes.0);
    let unix = format!("echo mine > \"$(dirname \"$0\")/a.pdf\"\n{}", makes.1);
    let slow = stand_in(dir.path(), &windows, &unix);
    assert_eq!(put(&slow, SaveGuard::Absent), Err(SaveError::Conflict));
    assert!(std::fs::read(&path).expect("read").starts_with(b"mine"));
}

/// 開いたページは、ブラウザが読むまで残す。開けなければ残さない。
#[test]
fn a_printed_page_stays_only_if_it_was_opened() {
    let tools = Tools { draw: &Pen, fetch: &Folder(None) };
    let page = page("a", Format::Text, None);
    let opened = print(&page, &tools, |_| Ok(()), &Control::default()).expect("a page");
    let html = std::fs::read_to_string(&opened).expect("still there");
    assert!(html.contains("print()"), "{html}");
    std::fs::remove_dir_all(opened.parent().expect("a folder")).expect("remove");

    let place = std::cell::RefCell::new(PathBuf::new());
    let fails = |path: &Path| {
        place.replace(path.into());
        Err(std::io::Error::other("no browser"))
    };
    assert_eq!(print(&page, &tools, fails, &Control::default()), Err("no browser".into()));
    assert!(place.borrow().is_absolute() && !place.borrow().exists());
}

/// 待っている間にやめられる。
#[test]
fn waiting_for_the_browser_can_be_given_up() {
    let dir = tempfile::tempdir().expect("temp dir");
    let seconds = crate::ENDLESS;
    let browser =
        stand_in(dir.path(), &format!("ping -n {seconds} 127.0.0.1 >nul"), &format!("sleep {seconds}"));
    let (control, started) = (Control::default(), Instant::now());
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| made(Some(&browser), &control));
        std::thread::sleep(Duration::from_millis(100));
        control.stop();
        assert_eq!(waiting.join().expect("no panic"), Err("stopped".into()));
    });
    assert!(started.elapsed() < crate::LIMIT);
}

/// 本物で作ったもの。`cargo test -p host -- --ignored real_browser` で動かす。
#[test]
#[ignore = "ブラウザを起こす。リリースの前と、頼み方を変えたときに動かす"]
fn a_real_browser_makes_a_pdf() {
    let browser = platform::pdf_browser().expect("a browser");
    let bytes = made(Some(&browser), &Control::default()).expect("a PDF");
    assert!(bytes.starts_with(b"%PDF-") && bytes.len() > 1000, "{}", bytes.len());
}

#[test]
fn a_scratch_folder_goes_away() {
    let dir = tempfile::tempdir().expect("temp dir");
    let scratch = Scratch::new(dir.path(), HOUR).expect("a folder");
    let path = scratch.path().to_owned();
    std::fs::write(path.join("a"), "").expect("write");
    drop(scratch);
    assert!(!path.exists());
}

/// 残したものは、時間が過ぎてから消す。ほかの名前のものには触らない。
#[test]
fn what_was_kept_is_swept_later() {
    let dir = tempfile::tempdir().expect("temp dir");
    let scratch = Scratch::new(dir.path(), HOUR).expect("a folder");
    let kept = scratch.path().to_owned();
    scratch.keep();
    let name = kept.file_name().expect("a name").to_string_lossy().into_owned();
    let others =
        [format!("{name}0"), name.replace("scratch", "other"), "a".into()].map(|n| dir.path().join(n));
    others.iter().for_each(|other| std::fs::create_dir(other).expect("a folder"));
    drop(Scratch::new(dir.path(), HOUR));
    assert!(kept.exists(), "まだ読んでいるかもしれない");
    std::thread::sleep(Duration::from_millis(20));
    drop(Scratch::new(dir.path(), Duration::from_millis(1)));
    assert!(!kept.exists() && others.iter().all(|other| other.exists()));
}

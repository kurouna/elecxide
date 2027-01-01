//! 紙に出す。
//! 元: elecxzy `keybinds/PdfExportCommands.test.ts`、`utils/pdfDocument.test.ts` (名前)、`utils/pdfExportOptions.test.ts`

use editor::{
    Effect, FileDialog, FileStamp, Format, Manuscript, Page, Reply, Request, SaveError, SaveGuard, SavedFile,
    Task,
};
use settings::Settings;
use testkit::{Harness, root};

use super::open;

/// 頼んだ、最後の仕事。
fn asked(h: &mut Harness) -> (Request, Task) {
    let at = h.effects.iter().rposition(|e| matches!(e, Effect::Start(..))).expect("a task");
    let Effect::Start(request, task) = h.effects.remove(at) else { unreachable!() };
    (request, task)
}

/// 書き出す頼み。
fn export(h: &mut Harness) -> (Request, Page, paper::Layout, String, SaveGuard) {
    match asked(h) {
        (request, Task::ExportPdf { page, layout, path, guard }) => {
            let path = path.strip_prefix(root()).expect("in the folder").display().to_string();
            (request, page, layout, path, guard)
        }
        (_, other) => panic!("{other:?}"),
    }
}

/// ミニバッファで名前を答える。
fn export_to(h: &mut Harness, name: &str) {
    h.keys("C-u M-x").type_text("export-buffer-to-pdf").keys("Enter C-a C-k").type_text(name).keys("Enter");
}

fn dialog(h: &mut Harness) -> (Request, FileDialog) {
    let at = h.effects.iter().position(|e| matches!(e, Effect::Choose(..))).expect("a dialog");
    let Effect::Choose(request, choice) = h.effects.remove(at) else { unreachable!() };
    (request, choice)
}

fn choose(h: &mut Harness, name: &str) {
    let (request, _) = dialog(h);
    h.answer_to(request, Reply::Chosen(Ok(Some(root().join(name)))), true);
}

fn saved(result: Result<(), SaveError>) -> Reply {
    Reply::Saved(result.map(|()| SavedFile { stamp: FileStamp { modified: None, len: 1 } }))
}

fn text(page: &Page) -> (String, Format) {
    let Manuscript::Text(text, format) = &page.manuscript else { panic!("{page:?}") };
    (text.to_string(), *format)
}

fn nothing_is_asked(h: &Harness) -> bool {
    !h.effects.iter().any(|e| matches!(e, Effect::Start(..) | Effect::Choose(..)))
}

#[test]
fn the_system_dialog_is_asked_for_the_name() {
    let mut h = Harness::default();
    open(&mut h, "a.b.txt", "日本");
    h.command("export-buffer-to-pdf");
    assert!(h.editor.prompt().is_none());
    let (request, choice) = dialog(&mut h);
    assert_eq!(choice, FileDialog::Save { dir: root(), name: "a.b.pdf".into() });
    h.answer_to(request, Reply::Chosen(Ok(Some(root().join("c.PDF")))), true);
    let (request, page, _, path, guard) = export(&mut h);
    assert_eq!((path.as_str(), guard), ("c.PDF", SaveGuard::Overwrite), "上書きは、画面が尋ねた");
    assert_eq!((text(&page), page.title.as_str()), (("日本".into(), Format::Text), "a.b.txt"));
    assert_eq!((page.dir, page.tab_width), (Some(root()), 4));
    assert_eq!(h.message(), "Exporting c.PDF… (C-g to cancel)");
    h.answer_to(request, saved(Ok(())), true);
    assert_eq!(h.message(), format!("Exported {}", root().join("c.PDF").display()));
}

/// 画面が尋ねたのは、答えた名前についてだけ。変えた名前のファイルは、黙って消さない。
#[test]
fn a_name_without_the_extension_gets_one() {
    for (typed, expected) in [("report", "report.pdf"), ("v1.2", "v1.2.pdf"), ("a.txt", "a.txt.pdf")] {
        let mut h = Harness::new("a|");
        h.command("export-buffer-to-pdf");
        choose(&mut h, typed);
        let (_, _, _, path, guard) = export(&mut h);
        assert_eq!((path.as_str(), guard), (expected, SaveGuard::Absent), "{typed}");
    }
}

#[test]
fn closing_the_dialog_exports_nothing() {
    let mut h = Harness::new("a|");
    h.command("export-buffer-to-pdf");
    let (request, _) = dialog(&mut h);
    h.answer_to(request, Reply::Chosen(Ok(None)), true);
    assert!(nothing_is_asked(&h));

    h.command("export-buffer-to-pdf").keys("C-x k Enter");
    choose(&mut h, "a.pdf");
    assert!(nothing_is_asked(&h));
    assert_eq!(h.message(), "Not saved: the buffer is closed");
}

#[test]
fn a_prefix_argument_asks_in_the_minibuffer() {
    let mut h = Harness::new("a|");
    h.keys("C-u M-x").type_text("export-buffer-to-pdf").keys("Enter");
    let (label, typed) = h.editor.prompt().expect("a prompt");
    assert_eq!((label, typed.to_owned()), ("Export PDF to: ", root().join("test.pdf").display().to_string()));
    h.keys("C-g");
    assert!(nothing_is_asked(&h));
    h.keys("C-u M-x").type_text("export-buffer-to-pdf").keys("Enter Enter");
    let (_, _, _, path, guard) = export(&mut h);
    assert_eq!((path.as_str(), guard), ("test.pdf", SaveGuard::Absent));
}

/// 名前に使えない文字のあるバッファ。
#[test]
fn a_buffer_without_a_file_is_named_after_itself() {
    let mut h = Harness::default();
    h.command("scratch-buffer").command("export-buffer-to-pdf");
    assert_eq!(dialog(&mut h).1, FileDialog::Save { dir: root(), name: "scratch.pdf".into() });
}

fn is_asking(h: &Harness) -> bool {
    h.editor.prompt().is_some_and(|(label, _)| label.contains("overwrite"))
}

#[test]
fn an_existing_pdf_is_replaced_only_on_a_yes() {
    for (answer, writes) in [("y", true), ("n", false), ("C-g", false)] {
        let mut h = Harness::new("a|");
        export_to(&mut h, "b");
        let (request, ..) = export(&mut h);
        h.answer_to(request, saved(Err(SaveError::Conflict)), true);
        h.elapse();
        assert!(is_asking(&h), "{answer}");
        h.keys(answer);
        assert_eq!(nothing_is_asked(&h), !writes, "{answer}");
        if writes {
            let (_, page, _, path, guard) = export(&mut h);
            assert_eq!((path.as_str(), guard), ("b.pdf", SaveGuard::Overwrite));
            assert_eq!(text(&page).0, "a");
        }
    }
}

/// 待つ間に別のバッファへ移っても、頼んだものを上書きする。
#[test]
fn the_question_is_about_the_buffer_that_was_exported() {
    let mut h = Harness::new("a|");
    export_to(&mut h, "b.pdf");
    let (request, ..) = export(&mut h);
    h.open("other.txt", "o|");
    h.answer_to(request, saved(Err(SaveError::Conflict)), true);
    h.elapse();
    h.keys("y");
    assert_eq!(export(&mut h).1.title, "test.txt");
}

#[test]
fn a_failure_says_why_and_waiting_can_be_given_up() {
    let mut h = Harness::new("a|");
    export_to(&mut h, "b.pdf");
    let (request, ..) = export(&mut h);
    h.answer_to(request, saved(Err(SaveError::Other("no browser".into()))), true);
    assert_eq!(h.message(), format!("Not exported: {}: no browser", root().join("b.pdf").display()));

    export_to(&mut h, "b.pdf");
    let (request, ..) = export(&mut h);
    h.keys("C-g");
    assert!(h.effects.iter().any(|e| matches!(e, Effect::Cancel(gone) if *gone == request)));
    h.answer_to(request, saved(Ok(())), true);
    assert_eq!(h.message(), "Canceled");
}

/// 見せている形のまま出す。題と名前は、元のファイルのもの。
#[test]
fn a_preview_goes_to_paper_as_it_is_shown() {
    let mut h = Harness::default();
    open(&mut h, "a.md", "# x");
    h.keys("C-c v").command("export-buffer-to-pdf");
    let (request, choice) = dialog(&mut h);
    assert_eq!(choice, FileDialog::Save { dir: root(), name: "a.pdf".into() });
    h.answer_to(request, Reply::Chosen(Ok(Some(root().join("a.pdf")))), true);
    let (_, page, ..) = export(&mut h);
    assert_eq!((text(&page), page.title.as_str()), (("# x".into(), Format::Markdown), "a.md"));
}

#[test]
fn the_sheet_follows_the_settings() {
    let sheet = |json: &str| {
        let mut settings = Settings::default();
        assert_eq!(settings.read(json), Vec::<String>::new());
        let mut h = Harness::with_settings(settings);
        export_to(&mut h, "b.pdf");
        let paper::Layout { width, height, margin, has_header } = export(&mut h).2;
        (width, height, margin, has_header)
    };
    assert_eq!(sheet("{}"), (210., 297., 15., false));
    let all = r#"{"pdfExportPageSize": "Letter", "pdfExportLandscape": true, "pdfExportMarginMm": 0,
        "pdfExportHeaderFooter": true}"#;
    assert_eq!(sheet(all), (279.4, 215.9, 0., true));
}

#[test]
fn printing_is_left_to_the_browser() {
    let mut h = Harness::new("a|");
    h.keys("C-c p");
    let (request, Task::Print(page)) = asked(&mut h) else { panic!("not a print") };
    assert_eq!((text(&page).0.as_str(), page.title.as_str()), ("a", "test.txt"));
    h.answer_to(request, Reply::Done(Ok("p".into())), true);
    assert_eq!(h.message(), "Opened in the browser to print");
    h.keys("C-c p");
    let (request, _) = asked(&mut h);
    h.answer_to(request, Reply::Done(Err("Cannot print: x".into())), true);
    assert_eq!(h.message(), "Cannot print: x");
}

/// 名前を尋ねた後で断らない。
#[test]
fn too_much_is_refused_at_once() {
    let mut h = Harness::default();
    open(&mut h, "a.txt", &"x".repeat(constants::paper::MAX_BYTES + 1));
    for command in ["print-buffer", "export-buffer-to-pdf"] {
        h.command(command);
        assert_eq!((h.message(), nothing_is_asked(&h)), ("Too large to put on paper", true), "{command}");
    }
}

/// 終えると、頼んだものが黙って無くなる。できてから終え、できなければ終えずに伝える。
#[test]
fn quitting_waits_for_the_pdf() {
    let quits = |h: &Harness| h.effects.iter().any(|e| matches!(e, Effect::Quit));
    let start = || {
        let mut h = Harness::default();
        open(&mut h, "a.txt", "a");
        export_to(&mut h, "b.pdf");
        let (request, ..) = export(&mut h);
        h.keys("C-x C-c");
        assert!(!quits(&h) && h.message().starts_with("Waiting for the PDF"), "{}", h.message());
        (h, request)
    };
    let (mut h, request) = start();
    h.answer_to(request, saved(Ok(())), true);
    assert!(quits(&h));

    let (mut h, request) = start();
    h.answer_to(request, saved(Err(SaveError::Other("x".into()))), true);
    assert!(!quits(&h) && h.message().starts_with("Not exported"), "{}", h.message());

    let (mut h, _) = start();
    h.keys("C-g");
    assert!(!quits(&h), "終えるのもやめる");
    h.keys("C-x C-c");
    assert!(quits(&h), "もう待つものは無い");
}

/// 印刷も同じ。ブラウザに渡す前に終えると、何も開かない。
#[test]
fn quitting_waits_for_the_page_to_print() {
    let start = || {
        let mut h = Harness::default();
        open(&mut h, "a.txt", "a");
        h.hold = true;
        h.command("print-buffer");
        let print = |e: &Effect| match e {
            Effect::Start(request, Task::Print(_)) => Some(*request),
            _ => None,
        };
        let request = h.effects.iter().find_map(print).expect("print");
        h.keys("C-x C-c");
        assert!(!h.has_quit() && h.message().starts_with("Waiting for the page"), "{}", h.message());
        (h, request)
    };
    let (mut h, request) = start();
    h.answer_to(request, Reply::Done(Ok("a.txt".into())), true);
    assert!(h.has_quit());

    let (mut h, request) = start();
    h.answer_to(request, Reply::Done(Err("no browser".into())), true);
    assert_eq!((h.has_quit(), h.message()), (false, "no browser"));

    let (mut h, _) = start();
    h.keys("C-g");
    assert!(!h.has_quit(), "終えるのもやめる");
    h.keys("C-x C-c");
    assert!(h.has_quit(), "もう待つものは無い");
}

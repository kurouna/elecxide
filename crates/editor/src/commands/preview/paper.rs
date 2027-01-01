//! バッファを紙に出す。プレビューなら、見せている形のまま出す。だから、どのバッファにも効くが、プレビューの隣に置く。

use std::path::{Path, PathBuf};

use constants::paper::MAX_BYTES;
use document::Format;
use paper::Layout;
use settings::Settings;

use crate::command::{ArgSpec, CommandResult, CommandSpec, Context};
use crate::commands::files::dialog;
use crate::commands::{TEXT, prompt};
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{FileDialog, Manuscript, Page, Reply, Request, SaveError, SaveGuard, Task};
use crate::model::buffer::{Buffer, BufferId};
use crate::model::refusal::GONE;
use crate::outside::files::Conflict;
use crate::outside::jobs::Answer;

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("print-buffer", "Print the buffer, through the web browser", TEXT, print)
        .requires(can_be_put),
    CommandSpec::new(
        "export-buffer-to-pdf",
        "Save the buffer as a PDF; C-u asks for its name here",
        TEXT,
        |c| {
            let id = c.editor.view().buffer;
            if !c.arg(0).is_empty() {
                return c.editor.export_pdf(id, with_extension(c.arg(0).into()), SaveGuard::Absent);
            }
            let choice = FileDialog::Save { dir: c.editor.base_dir(), name: name_for(c.editor, id) };
            dialog::show(c, choice, Some(id), |e, answer, _| {
                let Some((id, chosen)) = dialog::destination(e, answer) else { return };
                let path = with_extension(chosen.clone());
                // 上書きしてよいかは、画面が尋ねた。ただし、答えた名前についてだけ
                let guard = if path == chosen { SaveGuard::Overwrite } else { SaveGuard::Absent };
                if let Err(reason) = e.export_pdf(id, path, guard) {
                    e.echo(reason);
                }
            })
        },
    )
    .requires(can_be_put)
    .args(&[TO]),
];

const TO: ArgSpec = prompt::new_file(|_| "Export PDF to: ".into())
    .initial(|ask| {
        let e = ask.editor;
        paths::under(&e.base_dir(), Path::new(&name_for(e, e.view().buffer))).display().to_string()
    })
    .needed(|ask| ask.prefix.is_some());

fn can_be_put(e: &Editor) -> CommandResult {
    page_of(e, e.view().buffer).map(drop)
}

/// PDF を作っている途中のもの。
#[derive(Debug)]
struct Export {
    request: Request,
    buffer: BufferId,
    path: PathBuf,
}

#[derive(Debug, Default)]
pub(crate) struct Exports(Vec<Export>);

fn page_of(e: &Editor, id: BufferId) -> Result<Page, String> {
    let (source, format) = origin(e, id)?;
    if source.is_unread {
        return Err("The file is not read yet".into());
    }
    if source.text().len() > MAX_BYTES {
        return Err("Too large to put on paper".into());
    }
    Ok(Page {
        manuscript: Manuscript::Text(source.text().clone(), format),
        title: source.name.clone(),
        dir: source.dir().map(ToOwned::to_owned),
        tab_width: e.settings().tab_width,
    })
}

/// 紙に出す本文と、その読み方。プレビューなら、その元。
fn origin(e: &Editor, id: BufferId) -> Result<(&Buffer, Format), String> {
    let previews = &e.features.previews;
    let shown = previews.source_of(id).and_then(|source| e.buffers.get(source)).zip(previews.format_of(id));
    shown.or_else(|| Some((e.buffers.get(id)?, Format::Text))).ok_or(GONE.into())
}

/// PDF の名前の案。
fn name_for(e: &Editor, id: BufferId) -> String {
    let Ok((source, _)) = origin(e, id) else { return String::new() };
    let name = match source.path.as_deref().and_then(Path::file_stem) {
        Some(stem) => stem.to_string_lossy().into_owned(),
        // `*scratch*` のような名前には、ファイルに使えない文字がある
        None => source.name.chars().filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c)).collect(),
    };
    let name = name.trim();
    format!("{}.pdf", if name.is_empty() { "untitled" } else { name })
}

/// `.pdf` で終わる名前にする。書いてある拡張子は残す。`report.v2` の `v2` を落とすと、別の名前になる。
fn with_extension(path: PathBuf) -> PathBuf {
    if path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("pdf")) {
        return path;
    }
    let mut path = path.into_os_string();
    path.push(".pdf");
    path.into()
}

fn layout(settings: &Settings) -> Layout {
    let (width, height) = settings.pdf_page_size.millimetres();
    let (width, height) = if settings.pdf_landscape { (height, width) } else { (width, height) };
    Layout { width, height, margin: settings.pdf_margin as f32, has_header: settings.pdf_header_footer }
}

fn print(c: &mut Context<'_>) -> CommandResult {
    let e = &mut *c.editor;
    let task = Task::Print(page_of(e, e.view().buffer)?);
    let request = e.start_awaited(
        task,
        |e, answer, _| {
            e.end_waiting(answer.request);
            match answer.reply {
                Reply::Done(Err(reason)) => {
                    // 終えるのを待っていたなら、やめる。終えてしまうと、できなかったことが伝わらない
                    e.files.cancel_quit();
                    e.echo(reason);
                }
                _ => e.echo("Opened in the browser to print"),
            }
        },
        Editor::cancel,
    );
    e.hold_quit(request, "Waiting for the page to print… (C-g to cancel)");
    // 図が無ければ、すぐに終わる
    e.begin_quick_waiting(request, "Preparing to print".into());
    Ok(())
}

impl Editor {
    fn export_pdf(&mut self, id: BufferId, path: PathBuf, guard: SaveGuard) -> CommandResult {
        let (page, layout) = (page_of(self, id)?, layout(self.settings()));
        let label = format!("Exporting {}", paths::name_of(&path));
        let task = Task::ExportPdf { page, layout, path: path.clone(), guard };
        let request = self.start_awaited(
            task,
            |e, answer, _| e.exported(answer),
            |e, request| {
                e.cancel(request);
                e.take_export(request);
            },
        );
        self.hold_quit(request, "Waiting for the PDF… (C-g to cancel)");
        self.features.exports.0.push(Export { request, buffer: id, path });
        self.begin_waiting(request, label);
        Ok(())
    }

    fn take_export(&mut self, request: Request) -> Option<Export> {
        let exports = &mut self.features.exports.0;
        let at = exports.iter().position(|export| export.request == request)?;
        Some(exports.remove(at))
    }

    fn exported(&mut self, answer: Answer) {
        self.end_waiting(answer.request);
        let Some(Export { buffer, path, .. }) = self.take_export(answer.request) else { return };
        let Reply::Saved(result) = answer.reply else { return };
        let Err(error) = result else { return self.echo(format!("Exported {}", path.display())) };
        // 終えるのを待っていたなら、やめる。終えてしまうと、できなかったことが伝わらない
        self.files.cancel_quit();
        let reason = match error {
            SaveError::Conflict if self.buffers.get(buffer).is_some() => {
                let overwrite = |e: &mut Self, id, path| e.export_pdf(id, path, SaveGuard::Overwrite);
                return self.ask_to_overwrite(Conflict { buffer, path, overwrite });
            }
            SaveError::Other(reason) => reason,
            SaveError::Conflict | SaveError::Unencodable(_) => "it is already there".into(),
        };
        self.echo(format!("Not exported: {}: {reason}", path.display()));
    }
}

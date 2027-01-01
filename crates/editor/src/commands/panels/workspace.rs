//! ワークスペースのファイル (`*.code-workspace`) を開く、書く、閉じる。
//!
//! 見せるフォルダの並びは [`Tree`](super::tree::Tree) が持ち、ここはそれをファイルと行き来させる。

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use style::Face;
use text::{LineEnding, Text, normalize_newlines};
use workspace::{EXTENSION, Folder};

use crate::command::{ArgSpec, Ask, CommandResult, CommandSpec, Context, Source};
use crate::commands::panels::tree::{FILES, Root};
use crate::commands::{NONE, prompt};
use crate::editor::Editor;
use crate::environment::{Environment, paths};
use crate::event::{LoadedFile, OpenError, Reply, Request, SaveError, SaveGuard, SaveRequest, Task};
use crate::model::listing::Page;
use crate::outside::files::{OpenPlan, OpenUse};
use crate::outside::jobs::Answer;

/// 開いているファイルを覚える名前。
const FILE: &str = "workspaceFile";
/// 新しく書くファイルの文字コード。
const ENCODING: &str = "utf-8";
/// まだ書いていない変更がある印。
const CHANGED: &str = " ●";

/// 開いているワークスペースのファイル。
#[derive(Debug)]
struct Opened {
    path: PathBuf,
    /// 最後に読み書きしたときの並び。書いてあるままなので、ファイルを移せば、指す所も変わる。
    written: Vec<Folder>,
}

/// 書き終わったら続けてすること。
#[derive(Clone, Debug)]
enum After {
    Stay,
    Open(PathBuf),
    Close,
}

#[derive(Debug)]
struct Writing {
    request: Request,
    path: PathBuf,
    /// 書くことにしたときの並び。
    folders: Vec<Root>,
    /// ファイルに書いた並び。
    written: Vec<Folder>,
    after: After,
}

#[derive(Debug, Default)]
pub(crate) struct Workspace {
    opened: Option<Opened>,
    writing: Option<Writing>,
}

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("open-workspace", "Open a workspace file and show its folders", NONE, |c| {
        let after = After::Open(PathBuf::from(c.arg(0)));
        leave(c, 1, after)
    })
    .requires(is_settled)
    .args(&[prompt::file(|_| "Open workspace: ".into()), SAVE_FIRST, SAVE_AS.needed(is_saved_first)]),
    CommandSpec::new(
        "save-workspace",
        "Save the folders of the file tree to the workspace file",
        NONE,
        |c| {
            let opened = c.editor.features.workspace.opened.as_ref().map(|opened| opened.path.clone());
            let path = opened.unwrap_or_else(|| PathBuf::from(c.arg(0)));
            c.editor.save_workspace(path, After::Stay)
        },
    )
    .requires(has_folders)
    .args(&[SAVE_AS.needed(|ask| ask.editor.features.workspace.opened.is_none())]),
    CommandSpec::new(
        "save-workspace-as",
        "Save the folders of the file tree to a new workspace file",
        NONE,
        |c| {
            let path = PathBuf::from(c.arg(0));
            c.editor.save_workspace(path, After::Stay)
        },
    )
    .requires(has_folders)
    .args(&[SAVE_AS]),
    CommandSpec::new("close-workspace", "Remove every added folder from the file tree", NONE, |c| {
        leave(c, 0, After::Close)
    })
    .requires(is_settled)
    .args(&[SAVE_FIRST, SAVE_AS.needed(is_saved_first)]),
];

const SAVE_FIRST: ArgSpec = prompt::yes_or_no(|ask| {
    let what = match &ask.editor.features.workspace.opened {
        Some(_) => format!("workspace {}", workspace_name(ask.editor)),
        None => "the added folders".into(),
    };
    format!("Save {what} first? (y or n) ")
})
.needed(|ask| ask.editor.has_unsaved_folders());

/// 先に書くことにしたが、書く所がまだ無い。
fn is_saved_first(ask: &Ask<'_>) -> bool {
    ask.editor.features.workspace.opened.is_none() && ask.args.last().is_some_and(|answer| answer == "y")
}

/// 書いている間に別のものに替えると、どの並びがどのファイルのものか、分からなくなる。
fn is_settled(e: &Editor) -> CommandResult {
    if e.is_saving_workspace() { Err("The workspace is still being saved".into()) } else { Ok(()) }
}

const SAVE_AS: ArgSpec =
    ArgSpec::new(Source::File, |_| "Save workspace as: ".into()).initial(suggested).check(|ask, typed| {
        let e = ask.editor;
        if typed.trim().is_empty() || typed.ends_with(std::path::is_separator) {
            return Err("Type a file name".into());
        }
        let mut path = paths::resolve(&typed, &e.base_dir(), &e.env);
        if !is_workspace(&path) {
            path.as_mut_os_string().push(format!(".{EXTENSION}"));
        }
        Ok(path.to_string_lossy().into_owned())
    });

/// 開いているファイルか、初めのフォルダの名前を付けたもの。
fn suggested(ask: &Ask<'_>) -> String {
    let e = ask.editor;
    if let Some(opened) = &e.features.workspace.opened {
        return opened.path.display().to_string();
    }
    let first = e.features.tree.folders.first().map(Root::label).unwrap_or_default();
    // ドライブそのものには、ファイルの名前にできる呼び名が無い
    let name = if first.contains([':', '/', '\\']) { "workspace" } else { &first };
    format!("{}{name}.{EXTENSION}", paths::dir_label(&e.base_dir()))
}

fn workspace_name(e: &Editor) -> String {
    let path = e.features.workspace.opened.as_ref().map(|opened| opened.path.as_path());
    path.and_then(Path::file_stem).unwrap_or_default().to_string_lossy().into_owned()
}

/// 書くものがあるか。開いているファイルなら、空の並びも書ける。
fn has_folders(e: &Editor) -> CommandResult {
    let is_empty = e.features.tree.folders.is_empty() && e.features.workspace.opened.is_none();
    if is_empty { Err("No folder to save: add one with M-x add-folder-to-workspace".into()) } else { Ok(()) }
}

/// ワークスペースのファイルの名前か。
fn is_workspace(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION))
}

/// 今のものを手放す。`n` 番目の答えが `y` なら、先に書く。その次の答えは、書く所。
fn leave(c: &mut Context<'_>, n: usize, after: After) -> CommandResult {
    if c.arg(n) != "y" {
        c.editor.finish_leaving(after);
        return Ok(());
    }
    let opened = c.editor.features.workspace.opened.as_ref().map(|opened| opened.path.clone());
    let path = opened.unwrap_or_else(|| PathBuf::from(c.arg(n + 1)));
    c.editor.save_workspace(path, after)
}

/// ファイルに書いてある並びが指すフォルダ。`path` はそのファイル。
fn roots(folders: &[Folder], path: &Path, env: &Environment) -> Vec<Root> {
    let dir = path.parent().unwrap_or(path);
    let mut roots: Vec<Root> = Vec::new();
    for Folder { path, name } in folders {
        let path = paths::clean(&paths::join(dir, Path::new(path)));
        if !roots.iter().any(|root| paths::same_file(&root.path, &path, env)) {
            roots.push(Root { name: name.clone(), ..Root::new(path) });
        }
    }
    roots
}

fn merged(ours: &[Root], base: &[Root], theirs: &[Root], env: &Environment) -> Vec<Root> {
    workspace::merge(ours, base, theirs, |a, b| paths::same_file(&a.path, &b.path, env))
}

impl Workspace {
    /// ツリーの頭に出す、開いているものの名前。
    pub(super) fn headline(e: &Editor, page: &mut Page) {
        let workspace = &e.features.workspace;
        if workspace.opened.is_some() {
            let name = format!("Workspace: {}", workspace_name(e));
            let mark = if e.has_unsaved_folders() { CHANGED } else { "" };
            let end = name.len();
            page.line(
                &format!("{name}{mark}"),
                [(0..end, Face::Comment), (end..end + mark.len(), Face::Modified)],
                None,
            );
        }
    }
}

impl Editor {
    /// ふつうに開くときも、中身ではなくフォルダを見せるもの。
    ///
    /// 読み取り専用で開くときと、中の行へ行くときは、文字として見せる。文字として書き換えている途中なら、それを見せる。
    pub(crate) fn opens_as_workspace(&self, plan: &OpenPlan) -> bool {
        let is_edited = |id| self.buffers[id].is_modified();
        plan.usage.is_plain_visit()
            && is_workspace(&plan.path)
            && !self.buffer_visiting(&plan.path).is_some_and(is_edited)
    }

    /// ワークスペースの並び。
    fn workspace_folders(&self) -> Vec<Root> {
        let is_opened = self.features.workspace.opened.is_some();
        let folders = self.features.tree.folders.iter();
        folders.filter(|root| !(is_opened && root.is_visited)).cloned().collect()
    }

    /// 手放すと無くなるフォルダがあるか。
    fn has_unsaved_folders(&self) -> bool {
        match &self.features.workspace.opened {
            Some(opened) => roots(&opened.written, &opened.path, &self.env) != self.workspace_folders(),
            None => self.features.tree.folders.iter().any(|root| !root.is_visited),
        }
    }

    pub(crate) fn is_saving_workspace(&self) -> bool {
        self.features.workspace.writing.as_ref().is_some_and(|w| self.is_running(w.request))
    }

    fn finish_leaving(&mut self, after: After) {
        match after {
            After::Stay => {}
            After::Open(path) => self.start_opening(OpenPlan { path, usage: OpenUse::Workspace }),
            After::Close => {
                self.set_opened(None);
                self.set_folders(Vec::new());
                self.echo("Workspace closed");
            }
        }
    }

    /// 読んだファイルのフォルダを、ツリーに並べる。
    pub(crate) fn workspace_loaded(&mut self, path: &Path, loaded: &LoadedFile) {
        let folders = match workspace::read(&loaded.content) {
            Ok(folders) => folders,
            Err(reason) => return self.fail(format!("Cannot open {}: {reason}", path.display())),
        };
        let roots = roots(&folders, path, &self.env);
        // 選ぶと、そこまでのフォルダが開く。ネットワークの上のものは、使う人が選ぶまで開かない
        let first = roots.iter().map(|root| root.path.clone()).find(|path| !paths::is_network(path));
        self.set_folders(roots);
        self.set_opened(Some(Opened { path: path.to_owned(), written: folders }));
        first.into_iter().for_each(|first| self.select_in_tree(first));
        self.open_panel(&FILES);
        self.note_recent_file(path);
        self.echo(format!("Loaded workspace: {}", path.display()));
    }

    /// 並びをファイルに書く。前のファイルのほかの設定を残すため、読んでから書く。
    fn save_workspace(&mut self, path: PathBuf, after: After) -> CommandResult {
        is_settled(self)?;
        let folders = self.workspace_folders();
        let request =
            self.start(Task::Load { path: path.clone() }, None, |e, answer, _| e.write_workspace(answer));
        self.hold_quit(request, "Waiting for the workspace file…");
        self.features.workspace.writing =
            Some(Writing { request, path, folders, written: Vec::new(), after });
        Ok(())
    }

    fn write_workspace(&mut self, answer: Answer) {
        let writing = self.features.workspace.writing.take_if(|w| w.request == answer.request);
        let (Some(writing), Reply::Loaded(result)) = (writing, answer.reply) else { return };
        let (save, written) = match self.workspace_text(&writing.path, &writing.folders, result) {
            Ok(save) => save,
            Err(reason) => return self.workspace_not_saved(&writing.path, &reason),
        };
        let request = self.write(save, |e, answer, _| e.workspace_saved(answer));
        self.hold_quit(request, "Waiting for the workspace file…");
        self.features.workspace.writing = Some(Writing { request, written, ..writing });
    }

    /// `path` に書く中身と、その並び。`old` は、今そこにあるもの。
    fn workspace_text(
        &self,
        path: &Path,
        folders: &[Root],
        old: Result<LoadedFile, OpenError>,
    ) -> Result<(SaveRequest, Vec<Folder>), String> {
        let opened = self.features.workspace.opened.as_ref();
        let own = opened.filter(|opened| paths::same_file(&opened.path, path, &self.env));
        let old = match old {
            Ok(_) if own.is_none() => {
                return Err("the file already exists".into());
            }
            Ok(old) if old.lossy => return Err(format!("some bytes are not valid {}", old.encoding)),
            Ok(old) => Some(old),
            Err(OpenError::NotFound) => None,
            Err(OpenError::IsDirectory) => return Err("it is a directory".into()),
            Err(OpenError::Other(reason)) => return Err(reason),
        };
        let dir = path.parent().unwrap_or(path);
        let folder = |root: &Root| Folder {
            path: paths::relative(&root.path, dir, &self.env),
            name: root.name.clone(),
        };
        let place = |path: &str| paths::clean(&paths::join(dir, Path::new(path)));
        let is_same = |a: &str, b: &str| paths::same_file(&place(a), &place(b), &self.env);
        let line_ending = old.as_ref().and_then(|old| LineEnding::detect(&old.content));
        let guard = old.as_ref().map_or(SaveGuard::Absent, |old| SaveGuard::Unchanged(old.stamp));
        let encoding = old.as_ref().map_or(ENCODING.into(), |old| old.encoding.clone());
        let old = old.map(|old| normalize_newlines(old.content));
        // 開いた後に外で変わった分も残す
        let theirs = old.as_deref().map(workspace::listed).transpose()?.flatten();
        let folders = match (own, theirs) {
            (Some(own), Some(theirs)) => {
                let [base, theirs] = [&own.written, &theirs].map(|all| roots(all, path, &self.env));
                merged(folders, &base, &theirs, &self.env)
            }
            // 並びごと無くなっていても、すべて外したことにはしない
            _ => folders.to_vec(),
        };
        let folders: Vec<_> = folders.iter().map(folder).collect();
        let text = workspace::write(old.as_deref(), &folders, is_same)?;
        let written = workspace::read(&text)?;
        let save = SaveRequest {
            path: path.to_owned(),
            text: Text::from(text.as_str()),
            encoding,
            line_ending: line_ending.unwrap_or(self.env.line_ending),
            guard,
        };
        Ok((save, written))
    }

    fn workspace_saved(&mut self, answer: Answer) {
        let writing = self.features.workspace.writing.take_if(|w| w.request == answer.request);
        let (Some(Writing { path, folders, written, after, .. }), Reply::Saved(result)) =
            (writing, answer.reply)
        else {
            return;
        };
        let reason = match result {
            Ok(_) => {
                self.echo(format!("Saved workspace: {}", path.display()));
                self.note_recent_file(&path);
                // 書いている間に変えた分は、まだ書いていない
                let saved = roots(&written, &path, &self.env);
                let folders = merged(&self.features.tree.folders, &folders, &saved, &self.env);
                self.set_folders(folders);
                self.set_opened(Some(Opened { path, written }));
                self.features.tree.read_again();
                if self.has_unsaved_folders() && !matches!(after, After::Stay) {
                    return self.fail("The folders changed while they were saved; try again".into());
                }
                return self.finish_leaving(after);
            }
            Err(SaveError::Conflict) => "it changed on disk meanwhile; try again".into(),
            Err(SaveError::Unencodable(chars)) => {
                format!("its encoding has no {}", chars.into_iter().collect::<String>())
            }
            Err(SaveError::Other(reason)) => reason,
        };
        self.workspace_not_saved(&path, &reason);
    }

    fn workspace_not_saved(&mut self, path: &Path, reason: &str) {
        // 書き終わるのを待って終えることは、もうしない
        self.files.cancel_quit();
        self.fail(format!("Not saved: {}: {reason}", path.display()));
    }

    /// 開いているファイルを、次に起動したときのために覚える。
    fn set_opened(&mut self, opened: Option<Opened>) {
        let folder = |folder: &Folder| json!({ "path": folder.path, "name": folder.name });
        let kept = opened.as_ref().map(|opened| {
            let folders: Vec<_> = opened.written.iter().map(folder).collect();
            json!({ "path": opened.path, "folders": folders })
        });
        self.remember_state(FILE, kept.unwrap_or_default());
        self.features.workspace.opened = opened;
        self.features.tree.version += 1;
    }

    pub(super) fn restore_workspace(&mut self, state: &Map<String, Value>) {
        let folder = |value: &Value| {
            let text = |key| value.get(key).and_then(Value::as_str).map(str::to_owned);
            Some(Folder { path: text("path")?, name: text("name") })
        };
        let opened = state.get(FILE).and_then(|kept| {
            let path = PathBuf::from(kept.get("path")?.as_str()?);
            let written = kept.get("folders")?.as_array()?.iter().filter_map(folder).collect();
            path.is_absolute().then_some(Opened { path, written })
        });
        self.features.workspace = Workspace { opened, writing: None };
    }

    /// 名前の変わったフォルダかファイルの、後を追う。
    pub(super) fn workspace_moved(&mut self, from: &Path, to: &Path) {
        let Some(opened) = &self.features.workspace.opened else { return };
        if let Some(path) = paths::moved(&opened.path, from, to, &self.env) {
            let written = opened.written.clone();
            self.set_opened(Some(Opened { path, written }));
        }
    }
}

//! ファイルツリー。足したフォルダか、無ければ今のファイルのプロジェクトを見せる。
//!
//! 開いているフォルダの中身だけを裏で調べるので、プロジェクトの大きさによらない。

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use style::Face;

use crate::command::{ArgSpec, Ask, CommandResult, CommandSpec, Context, Source};
use crate::commands::panels::panel::{self, PanelSpec};
use crate::commands::{INTERNAL, NONE, TEXT, prompt};
use crate::editor::Editor;
use crate::event::{DirEntry, Reply, Task};
use crate::input::keymap::Layer;
use crate::model::buffer::BufferId;
use crate::model::listing::{More, Page, Target};
use crate::outside::files::{OpenPlan, OpenUse, Pane};
use crate::outside::jobs::Receiver;
use crate::outside::lookup::Lookup;
use crate::outside::paths;
use crate::window::windows::Edge;

pub(in crate::commands) const LAYER: Layer = Layer("file-tree");

const FOLDERS: &str = "workspaceFolders";
/// 見せないもの。
const HIDDEN: &str = ".git";

#[derive(Debug, Default)]
pub(crate) struct Tree {
    /// 使う人が足したフォルダ。
    folders: Vec<PathBuf>,
    /// 足したフォルダが無いときに見せる、最後に使ったプロジェクト。
    project: Option<PathBuf>,
    pub(crate) listed: Lookup<Vec<DirEntry>>,
    /// 見せているフォルダ。
    dirs: Vec<PathBuf>,
    /// 選んでおく行。そのとき見ていたバッファでいる間だけ有効。
    goal: Option<(BufferId, PathBuf)>,
    /// 途中のフォルダを開けてやったファイル。
    opened_to: Option<PathBuf>,
    /// 途中のフォルダを開けて行く先。着いたら無くなる。
    reach: Option<PathBuf>,
    /// 選んでおく項目の番号。
    at: Option<usize>,
    version: u64,
}

pub(in crate::commands) const FILES: PanelSpec = PanelSpec {
    name: "files",
    title: "Files",
    edge: Edge::Left,
    layer: Some(LAYER),
    stamp: |e| {
        let tree = &e.features.tree;
        let shown = u64::from(e.windows.target_view().buffer.0);
        vec![tree.version, tree.listed.version, tree.listed.doubts, e.projects.version, shown]
    },
    build,
    follow: |e, _| e.features.tree.at,
};

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("toggle-workspace-sidebar", "Show or hide the file tree", NONE, |c| {
        panel::toggle(c, &FILES)
    }),
    CommandSpec::new("dired", "Show a folder in the file tree", TEXT, |c| {
        let dir = PathBuf::from(c.arg(0));
        c.editor.visit_dir(dir);
        Ok(())
    })
    .args(&[prompt::directory(|_| "Dired: ".into())]),
    CommandSpec::new("add-folder-to-workspace", "Add a folder to the file tree", NONE, |c| {
        let dir = PathBuf::from(c.arg(0));
        c.editor.add_folder(dir);
        c.editor.open_panel(&FILES);
        Ok(())
    })
    .args(&[prompt::directory(|_| "Add folder: ".into())]),
    CommandSpec::new("close-workspace", "Remove every added folder from the file tree", NONE, |c| {
        c.editor.set_folders(Vec::new());
        c.echo("Workspace closed");
        Ok(())
    }),
    CommandSpec::new("tree-new-file", "Create a file in this folder", INTERNAL, |c| create(c, false))
        .args(&[name_in(|ask| format!("New file in {}: ", folder_label(ask)))]),
    CommandSpec::new("tree-new-folder", "Create a folder in this folder", INTERNAL, |c| create(c, true))
        .args(&[name_in(|ask| format!("New folder in {}: ", folder_label(ask)))]),
    CommandSpec::new("tree-rename", "Rename this file or folder", INTERNAL, |c| {
        let from = path_of(c.subject.as_ref()).ok_or(NOTHING_HERE)?;
        let to = PathBuf::from(c.arg(0));
        if from == to {
            return Err("File name unchanged".into());
        }
        c.editor.select_in_tree(to.clone());
        c.editor.rename(from, to);
        Ok(())
    })
    .requires(on_a_file)
    .args(&[name_in(|ask| format!("Rename {} to: ", name_label(ask))).initial(name_label)]),
    CommandSpec::new("tree-trash", "Move this file or folder to the trash", INTERNAL, trash)
        .requires(on_a_file)
        .args(&[prompt::yes_or_no(|ask| format!("Move {} to the trash? (y or n) ", name_label(ask)))
            .needed(|ask| {
                path_of(ask.subject).is_some_and(|p| !ask.editor.features.tree.folders.contains(&p))
            })]),
    CommandSpec::new("tree-reload", "Read the folders again", INTERNAL, |c| {
        c.editor.features.tree.listed.doubt();
        Ok(())
    }),
];

const NOTHING_HERE: &str = "No file here";

fn on_a_file(e: &Editor) -> CommandResult {
    path_of(e.subject().as_ref()).map(|_| ()).ok_or(NOTHING_HERE.into())
}

fn path_of(subject: Option<&Target>) -> Option<PathBuf> {
    subject.and_then(Target::path)
}

/// 選んでいる行のフォルダ。ファイルなら、それのあるフォルダ。
fn folder_of(subject: Option<&Target>) -> Option<PathBuf> {
    match subject? {
        Target::Folder(dir) => Some(dir.clone()),
        target => target.path()?.parent().map(Path::to_owned),
    }
}

fn folder_label(ask: &Ask<'_>) -> String {
    let dir = folder_of(ask.subject).unwrap_or_default();
    paths::dir_label(Path::new(&paths::short(&dir, &ask.editor.env)))
}

fn name_label(ask: &Ask<'_>) -> String {
    let path = path_of(ask.subject).unwrap_or_default();
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// 選んでいるフォルダの中の名前。絶対パスにして受け取る。
const fn name_in(label: fn(&Ask<'_>) -> String) -> ArgSpec {
    ArgSpec::new(Source::Text(""), label).check(|ask, typed| {
        if typed.trim().is_empty() {
            return Err("Type a name".into());
        }
        // 名前を変えるときは、フォルダも、それのあるフォルダの中の名前で呼ぶ
        let dir = match ask.command.name {
            "tree-rename" => path_of(ask.subject).and_then(|p| Some(p.parent()?.to_owned())),
            _ => folder_of(ask.subject),
        };
        let path = paths::resolve(&typed, &dir.ok_or(NOTHING_HERE)?, &ask.editor.env);
        Ok(path.to_string_lossy().into_owned())
    })
}

fn create(c: &mut Context<'_>, is_dir: bool) -> CommandResult {
    let path = PathBuf::from(c.arg(0));
    c.editor.select_in_tree(path.clone());
    let receive: Receiver = if is_dir {
        |e, answer, _| e.touched_tree(answer.reply, false)
    } else {
        |e, answer, _| e.touched_tree(answer.reply, true)
    };
    c.editor.start(Task::Create { path, is_dir }, None, receive);
    Ok(())
}

fn trash(c: &mut Context<'_>) -> CommandResult {
    let path = path_of(c.subject.as_ref()).ok_or(NOTHING_HERE)?;
    let tree = &c.editor.features.tree;
    if tree.folders.contains(&path) {
        let rest = tree.folders.iter().filter(|f| **f != path).cloned().collect();
        c.editor.set_folders(rest);
        c.echo(format!("Removed {} from the file tree", path.display()));
    } else if c.arg(0) == "y" {
        c.editor.start(Task::Trash(path), None, |e, answer, _| {
            if let Reply::Done(Ok(path)) = &answer.reply {
                e.mark_thrown_away(path);
                e.echo(format!("Moved {} to the trash", path.display()));
            }
            e.touched_tree(answer.reply, false);
        });
    }
    Ok(())
}

fn build(e: &mut Editor) -> Page {
    let shown = e.windows.target_view().buffer;
    let current = e.buffers[shown].path.clone();
    let roots = e.tree_roots();
    let tree = &mut e.features.tree;
    if current.is_some() && current != tree.opened_to {
        (tree.reach, tree.opened_to) = (current.clone(), current.clone());
    }
    let goal = tree.goal.as_ref().filter(|(at, _)| *at == shown).map(|(_, path)| path.clone());
    let wanted = goal.or(current);
    tree.dirs.clear();
    tree.at = None;
    let mut tree = Builder { wanted, page: Page::default(), e };
    for root in roots {
        let name = root.file_name().unwrap_or(root.as_os_str()).to_string_lossy().into_owned();
        tree.folder(&root, &name, 0);
    }
    tree.page.or_note("No folder. Press a to add one")
}

struct Builder<'a> {
    e: &'a mut Editor,
    /// 選んでおくもの。
    wanted: Option<PathBuf>,
    page: Page,
}

impl Builder<'_> {
    /// フォルダと、開いていればその中身。
    fn folder(&mut self, dir: &Path, name: &str, depth: usize) {
        let target = Target::Folder(dir.to_owned());
        let e = &mut *self.e;
        let rest = e.features.tree.reach.as_ref().and_then(|path| paths::below(path, dir, &e.env));
        let steps = rest.map_or(0, |rest| rest.components().count());
        if steps > 0 {
            e.features.panels.set_open(target.clone(), true);
        }
        // ネットワークの上のものは、使う人が開くまで調べない
        let opens_itself = depth == 0 && !paths::is_network(dir);
        let is_open = e.features.panels.is_open(&target, opens_itself);
        let face = if depth == 0 { Face::Heading } else { Face::Function };
        self.node(dir, name, Some(face), target, More { depth, is_open: Some(is_open), ..More::default() });
        if !is_open {
            return;
        }
        let e = &mut *self.e;
        e.features.tree.dirs.push(dir.to_owned());
        e.list_folder(dir);
        let Some(entries) = e.features.tree.listed.get(dir).cloned() else { return };
        if steps == 1 {
            e.features.tree.reach = None;
        }
        let entries = entries.iter().filter(|e| e.name != HIDDEN);
        let (folders, files): (Vec<_>, Vec<_>) = entries.partition(|e| e.is_dir);
        for DirEntry { name, .. } in folders {
            self.folder(&dir.join(name), name, depth + 1);
        }
        for DirEntry { name, .. } in files {
            let path = dir.join(name);
            let target = Target::File { path: path.clone(), spot: None };
            self.node(&path, name, None, target, More { depth: depth + 1, ..More::default() });
        }
    }

    fn node(&mut self, path: &Path, name: &str, face: Option<Face>, target: Target, more: More) {
        let env = &self.e.env;
        if self.wanted.as_ref().is_some_and(|wanted| paths::same_file(wanted, path, env)) {
            self.e.features.tree.at = Some(self.page.next_index());
        }
        let hint = paths::abbreviate(path, env);
        let spans = face.map(|face| (0..name.len(), face));
        self.page.node(name, spans, target, More { hint, ..more });
    }
}

impl Editor {
    /// 根になるフォルダ。
    fn tree_roots(&mut self) -> Vec<PathBuf> {
        let dir = self.buffers[self.windows.target_view().buffer].dir();
        if let Some(project) = dir.and_then(|dir| self.projects.get(dir)) {
            self.features.tree.project = Some(project.root.clone());
        }
        let tree = &self.features.tree;
        if tree.folders.is_empty() {
            return vec![tree.project.as_ref().unwrap_or(&self.env.current_dir).clone()];
        }
        tree.folders.clone()
    }

    /// フォルダの中身を、知らなければ裏で調べる。
    fn list_folder(&mut self, dir: &Path) {
        if self.features.tree.listed.wants(dir) {
            let request = self.start(Task::ListDir { dir: dir.to_owned() }, None, |e, answer, _| {
                if let Reply::Entries(entries) = answer.reply {
                    e.features.tree.listed.answered(answer.request, entries);
                }
            });
            self.features.tree.listed.asked(dir.to_owned(), request);
        }
    }

    /// 見せているフォルダ。隠していれば無い。
    pub(crate) fn tree_dirs(&self) -> impl Iterator<Item = &Path> {
        let is_shown = self.features.panels.is_shown(&FILES);
        self.features.tree.dirs.iter().filter(move |_| is_shown).map(PathBuf::as_path)
    }

    fn set_folders(&mut self, folders: Vec<PathBuf>) {
        self.remember_state(FOLDERS, json!(folders));
        self.features.tree.folders = folders;
        self.features.tree.version += 1;
    }

    fn add_folder(&mut self, dir: PathBuf) {
        if paths::is_network(&dir) {
            // 今、使う人が選んだものは調べてよい
            self.features.panels.set_open(Target::Folder(dir.clone()), true);
        }
        let mut folders = self.features.tree.folders.clone();
        if !folders.contains(&dir) {
            folders.push(dir.clone());
            self.set_folders(folders);
        }
        self.select_in_tree(dir);
    }

    /// フォルダをツリーで見せる。根の外のものなら、ツリーに足す。
    pub(crate) fn visit_dir(&mut self, dir: PathBuf) {
        if self.tree_roots().iter().any(|root| paths::below(&dir, root, &self.env).is_some()) {
            self.features.panels.set_open(Target::Folder(dir.clone()), true);
            self.select_in_tree(dir);
        } else {
            self.add_folder(dir);
        }
        self.open_panel(&FILES);
    }

    /// 途中のフォルダを開け、`path` の行が現れたら選ぶ。
    fn select_in_tree(&mut self, path: PathBuf) {
        let tree = &mut self.features.tree;
        tree.reach = Some(path.clone());
        tree.goal = Some((self.windows.target_view().buffer, path));
        tree.version += 1;
        self.features.panels.follow_again(&FILES);
    }

    /// ディスクに手を付けた後。
    fn touched_tree(&mut self, reply: Reply, opens: bool) {
        self.features.tree.listed.doubt();
        match reply {
            Reply::Done(Ok(path)) if opens => {
                self.leave_panel(true);
                let usage = OpenUse::Visit { read_only: false, pane: Pane::Here, spot: None };
                self.start_opening(OpenPlan { path, usage });
            }
            Reply::Done(Err(reason)) => self.echo(reason),
            _ => {}
        }
        self.check_files();
    }

    pub(crate) fn restore_folders(&mut self, state: &Map<String, Value>) {
        let folders = state.get(FOLDERS).and_then(Value::as_array).into_iter().flatten();
        let folders = folders.filter_map(Value::as_str).map(PathBuf::from).filter(|p| p.is_absolute());
        self.features.tree.folders = folders.collect();
    }
}

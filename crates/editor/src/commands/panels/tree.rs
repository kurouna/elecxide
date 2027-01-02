//! ファイルツリー。足したフォルダか、無ければ今のファイルのプロジェクトを見せる。
//!
//! 開いているフォルダの中身だけを裏で調べるので、プロジェクトの大きさによらない。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use style::Face;

use crate::command::{ArgSpec, Ask, CommandResult, CommandSpec, Context, Source};
use crate::commands::panels::panel::{self, Body, ListSpec, PanelSpec};
use crate::commands::panels::workspace::Workspace;
use crate::commands::{INTERNAL, NONE, TEXT, prompt};
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{DirEntry, Reply, Task};
use crate::model::buffer::BufferId;
use crate::model::file_kind::FileKind;
use crate::model::layer::Layer;
use crate::model::listing::{More, Page, Role, Target};
use crate::outside::files::OpenPlan;
use crate::outside::jobs::Receiver;
use crate::outside::lookup::Lookup;
use crate::window::windows::Edge;

pub(in crate::commands) const LAYER: Layer = Layer("file-tree");

const FOLDERS: &str = "workspaceFolders";
/// 見せないもの。
const HIDDEN: &str = ".git";

impl Tree {
    /// 使う人が足したフォルダか。
    fn is_root(&self, path: &Path) -> bool {
        self.folders.iter().any(|root| root.path == path)
    }

    /// 使う人が、自分で開け閉めした。
    pub(super) fn touched(&mut self, dir: &Path) {
        self.passed.remove(dir);
    }

    /// 使う人の頼みで、見せているフォルダを調べ直す。
    pub(super) fn read_again(&mut self) {
        self.again = self.dirs.iter().cloned().collect();
        self.listed.doubt();
    }
}

#[derive(Debug, Default)]
pub(crate) struct Tree {
    /// 使う人が足したフォルダ。
    pub(super) folders: Vec<Root>,
    /// 足したフォルダが無いときに見せる、最後に使ったプロジェクト。
    pub(in crate::commands) project: Option<PathBuf>,
    pub(crate) listed: Lookup<Vec<DirEntry>>,
    /// 見せているフォルダ。
    dirs: Vec<PathBuf>,
    /// 選んでおく行。そのとき見ていたバッファでいる間だけ有効。
    goal: Option<(BufferId, PathBuf)>,
    /// 途中のフォルダを開けてやったファイル。
    opened_to: Option<PathBuf>,
    /// 途中のフォルダを開けて行く先。着いたら無くなる。
    reach: Option<PathBuf>,
    /// 行く先の途中なので開けてやったフォルダ。使う人が開いたものとは違い、中を調べてよいとは限らない。
    passed: BTreeSet<PathBuf>,
    /// 使う人が名前で選んだフォルダ。行ができたら開く。名前は、大文字と小文字が違うことがある。
    chosen: Option<PathBuf>,
    /// 使う人が、もう 1 度調べるように頼んだフォルダ。
    again: BTreeSet<PathBuf>,
    /// 選んでおく項目の番号。
    at: Option<usize>,
    pub(super) version: u64,
}

/// 根に並べるもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Root {
    pub path: PathBuf,
    /// ワークスペースのファイルが付けた呼び名。
    pub name: Option<String>,
    /// 足したのではなく、見に行ったので並んでいる。開いているワークスペースには入れない。
    pub is_visited: bool,
}

impl Root {
    pub fn new(path: PathBuf) -> Self {
        Self { path, name: None, is_visited: false }
    }

    pub fn label(&self) -> String {
        self.name.clone().unwrap_or_else(|| paths::name_of(&self.path))
    }

    /// 覚えるときの形。呼び名が無ければ、パスだけ。
    fn kept(&self) -> Value {
        if self.name.is_none() && !self.is_visited {
            return json!(self.path);
        }
        json!({ "path": self.path, "name": self.name, "visited": self.is_visited })
    }

    fn restored(value: &Value) -> Option<Self> {
        let path = PathBuf::from(value.as_str().or_else(|| value.get("path")?.as_str())?);
        let name = value.get("name").and_then(Value::as_str).map(str::to_owned);
        let is_visited = value.get("visited").and_then(Value::as_bool).unwrap_or(false);
        path.is_absolute().then_some(Self { path, name, is_visited })
    }
}

pub(in crate::commands) const FILES: PanelSpec = PanelSpec {
    name: "files",
    title: "Files",
    edge: Edge::Left,
    body: Body::List(ListSpec {
        layer: Some(LAYER),
        stamp: |e| {
            let tree = &e.features.tree;
            let shown = u64::from(e.windows.target_view().buffer.0);
            vec![
                tree.version,
                tree.listed.version,
                tree.listed.doubts,
                e.projects.version,
                e.settings_version,
                shown,
            ]
        },
        build,
        follow: |e, _| e.features.tree.at,
    }),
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
        c.editor.add_folder(Root::new(dir));
        c.editor.open_panel(&FILES);
        Ok(())
    })
    .args(&[prompt::directory(|_| "Add folder: ".into())]),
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
        c.editor.rename(from, to, true)
    })
    .requires(on_a_file)
    .args(&[name_in(|ask| format!("Rename {} to: ", name_label(ask))).initial(name_label)]),
    CommandSpec::new("tree-trash", "Move this file or folder to the trash", INTERNAL, trash)
        .requires(on_a_file)
        .args(&[prompt::yes_or_no(|ask| format!("Move {} to the trash? (y or n) ", name_label(ask)))
            .needed(|ask| path_of(ask.subject).is_some_and(|p| !ask.editor.features.tree.is_root(&p)))]),
    CommandSpec::new("tree-reload", "Read the folders again", INTERNAL, |c| {
        c.editor.features.tree.read_again();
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
    paths::name_of(&path)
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
        paths::named(&paths::resolve(&typed, &dir.ok_or(NOTHING_HERE)?, &ask.editor.env))
    })
}

fn create(c: &mut Context<'_>, is_dir: bool) -> CommandResult {
    let path = PathBuf::from(c.arg(0));
    let receive: Receiver = if is_dir {
        |e, answer, _| e.made_in_tree(answer.reply, false)
    } else {
        |e, answer, _| e.made_in_tree(answer.reply, true)
    };
    let request = c.editor.start(Task::Create { path, is_dir }, None, receive);
    c.editor.hold_quit(request, "Waiting for the new file…");
    Ok(())
}

fn trash(c: &mut Context<'_>) -> CommandResult {
    let path = path_of(c.subject.as_ref()).ok_or(NOTHING_HERE)?;
    let tree = &c.editor.features.tree;
    if tree.is_root(&path) {
        let rest = tree.folders.iter().filter(|root| root.path != path).cloned().collect();
        c.editor.set_folders(rest);
        // 今のプロジェクトの中のものなら、そこでは閉じておく
        c.editor.features.panels.set_open(Target::Folder(path.clone()), false);
        c.echo(format!("Removed {} from the file tree", path.display()));
    } else if c.arg(0) == "y" {
        c.editor.move_to_trash(path, |e, answer, _| {
            if let Reply::Done(Ok(path)) = &answer.reply {
                e.mark_thrown_away(path);
                e.echo(format!("Moved {} to the trash", path.display()));
            }
            e.touched_tree(answer.reply);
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
    let mut page = Page::default();
    Workspace::headline(e, &mut page);
    let mut tree = Builder { wanted, page, e };
    for root in roots {
        tree.folder(&root.path, &root.label(), 0);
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
        if e.features.tree.chosen.take_if(|chosen| paths::same_file(chosen, dir, &e.env)).is_some() {
            e.choose_folder(dir);
        }
        let rest = e.features.tree.reach.as_ref().and_then(|path| paths::below(path, dir, &e.env));
        let steps = rest.map_or(0, |rest| rest.components().count());
        if steps > 0 && !e.features.panels.is_open(&target, false) {
            e.features.panels.set_open(target.clone(), true);
            e.features.tree.passed.insert(dir.to_owned());
        }
        // ネットワークの上のものは、使う人が開くまで調べない。リンクの先がそうかは、調べる側が見る
        let is_chosen = e.features.panels.is_open(&target, false) && !e.features.tree.passed.contains(dir);
        let opens_itself = depth == 0 && !paths::is_network(dir);
        let is_open = e.features.panels.is_open(&target, opens_itself);
        let (face, role) =
            if depth == 0 { (Face::Heading, Role::Heading) } else { (Face::Function, Role::Plain) };
        let more = More { depth, is_open: Some(is_open), role, ..More::default() };
        self.node(dir, name, Some(face), target, more);
        if !is_open {
            return;
        }
        let e = &mut *self.e;
        e.list_folder(dir, is_chosen);
        let Some(entries) = e.features.tree.listed.get(dir).cloned() else { return };
        e.features.tree.dirs.push(dir.to_owned());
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
            let role = Role::File(FileKind::of(&path));
            self.node(&path, name, None, target, More { depth: depth + 1, role, ..More::default() });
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
    fn tree_roots(&mut self) -> Vec<Root> {
        let dir = self.buffers[self.windows.target_view().buffer].dir();
        if let Some(project) = dir.and_then(|dir| self.projects.get(dir)) {
            self.features.tree.project = Some(project.root.clone());
        }
        let tree = &self.features.tree;
        if tree.folders.is_empty() {
            let project = tree.project.as_deref().unwrap_or_else(|| self.current_dir());
            return vec![Root::new(project.to_owned())];
        }
        tree.folders.clone()
    }

    /// フォルダの中身を、知らなければ裏で調べる。
    ///
    /// 使う人の選んだものでも、ひとりでに調べ直すときは確かめさせる。間に、よそへのリンクに替わっていることがある。
    fn list_folder(&mut self, dir: &Path, is_chosen: bool) {
        let tree = &mut self.features.tree;
        if tree.listed.wants(dir) {
            let is_first = tree.listed.get(dir).is_none();
            let is_asked = tree.again.remove(dir) || is_first || paths::is_network(dir);
            let is_chosen = is_chosen && is_asked;
            let task = Task::ListDir { dir: dir.to_owned(), is_chosen };
            let request = self.start(task, None, |e, answer, _| match answer.reply {
                Reply::Entries(entries) => e.features.tree.listed.answered(answer.request, entries),
                Reply::Withheld => {
                    let tree = &mut e.features.tree;
                    let Some(dir) = tree.listed.withheld(answer.request) else { return };
                    let was_passed = tree.passed.remove(&dir);
                    let target = Target::Folder(dir);
                    // 頼んだ後で使う人が選んでいれば、次に組み立てるときに、選んだものとして頼み直す
                    if was_passed || !e.features.panels.is_open(&target, false) {
                        let Target::Folder(dir) = &target else { return };
                        // その中へは行けない。よそへ行く途中なら、続ける
                        tree.reach.take_if(|path| paths::below(path, dir, &e.env).is_some());
                        // 使う人が開くのを待つ
                        e.features.panels.set_open(target, false);
                    }
                }
                _ => {}
            });
            self.features.tree.listed.asked(dir.to_owned(), request);
        }
    }

    /// 見せているフォルダ。隠していれば無い。
    pub(crate) fn tree_dirs(&self) -> impl Iterator<Item = &Path> {
        let is_shown = self.features.panels.is_shown(&FILES);
        self.features.tree.dirs.iter().filter(move |_| is_shown).map(PathBuf::as_path)
    }

    /// 使う人が足したフォルダ。見に行っただけのものは含めない。
    pub(crate) fn added_folders(&self) -> impl Iterator<Item = &Path> {
        self.features.tree.folders.iter().filter(|root| !root.is_visited).map(|root| &*root.path)
    }

    pub(super) fn set_folders(&mut self, folders: Vec<Root>) {
        self.remember_state(FOLDERS, folders.iter().map(Root::kept).collect());
        let tree = &mut self.features.tree;
        tree.folders = folders;
        tree.version += 1;
    }

    /// ファイルかフォルダの名前が変わった。足したフォルダなら、後を追う。
    pub(crate) fn tree_renamed(&mut self, from: &Path, to: &Path) {
        self.features.tree.read_again();
        self.workspace_moved(from, to);
        let mut folders = self.features.tree.folders.clone();
        for root in &mut folders {
            if let Some(path) = paths::moved(&root.path, from, to, &self.env) {
                root.path = path;
            }
        }
        if folders != self.features.tree.folders {
            self.set_folders(folders);
        }
    }

    /// 使う人が今選んだので、中を調べてよい。
    fn choose_folder(&mut self, dir: &Path) {
        self.features.tree.passed.remove(dir);
        self.features.panels.set_open(Target::Folder(dir.to_owned()), true);
    }

    fn add_folder(&mut self, root: Root) {
        let mut dir = root.path.clone();
        let mut folders = self.features.tree.folders.clone();
        match folders.iter_mut().find(|root| paths::same_file(&root.path, &dir, &self.env)) {
            Some(old) => {
                old.is_visited &= root.is_visited;
                dir.clone_from(&old.path);
            }
            None => folders.push(root),
        }
        self.choose_folder(&dir);
        self.set_folders(folders);
        self.select_in_tree(dir);
    }

    /// フォルダをツリーで見せる。根の外のものなら、ツリーに並べる。
    pub(crate) fn visit_dir(&mut self, dir: PathBuf) {
        if self.tree_roots().iter().any(|root| paths::below(&dir, &root.path, &self.env).is_some()) {
            self.features.tree.chosen = Some(dir.clone());
            self.select_in_tree(dir);
        } else {
            self.add_folder(Root { is_visited: true, ..Root::new(dir) });
        }
        self.open_panel(&FILES);
    }

    /// 途中のフォルダを開け、`path` の行が現れたら選ぶ。まだできていないものは渡さない。
    pub(crate) fn select_in_tree(&mut self, path: PathBuf) {
        let tree = &mut self.features.tree;
        tree.reach = Some(path.clone());
        tree.goal = Some((self.windows.target_view().buffer, path));
        tree.version += 1;
        self.features.panels.follow_again(&FILES);
    }

    /// 新しく作った後。
    fn made_in_tree(&mut self, reply: Reply, opens: bool) {
        if let Reply::Done(Ok(path)) = &reply {
            self.select_in_tree(path.clone());
            if opens {
                self.leave_panel(true);
                self.start_opening(OpenPlan::here(path.clone()));
            }
        }
        self.touched_tree(reply);
    }

    /// ディスクに手を付けた後。
    fn touched_tree(&mut self, reply: Reply) {
        self.features.tree.read_again();
        if let Reply::Done(Err(reason)) = reply {
            self.files.cancel_quit();
            self.echo(reason);
        }
        self.check_files();
    }

    pub(crate) fn restore_folders(&mut self, state: &Map<String, Value>) {
        let folders = state.get(FOLDERS).and_then(Value::as_array).into_iter().flatten();
        self.features.tree.folders = folders.filter_map(Root::restored).collect();
        self.restore_workspace(state);
    }
}

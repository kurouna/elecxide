//! 編集器の頼みごとへの返事。ディスクも git も、`Harness` の持つものでまねる。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use compare::Comparison;
use document::{Tools, typeset_with_drawings};
use editor::{
    DirEntry, Effect, FileState, FolderComparison, Format, HostEvent, Input, Likeness, LoadedFile,
    Manuscript, OpenError, Project, Renamed, Reply, Revision, SaveError, SaveGuard, SavedFile, Sheet, Task,
};

use crate::drawn::{Boxes, Shelf};
use crate::{Harness, root};

impl Harness {
    pub(crate) fn run_effects(&mut self) {
        loop {
            let effects = self.editor.take_effects();
            if effects.is_empty() {
                return;
            }
            for effect in effects {
                self.note_share(&effect);
                match effect {
                    Effect::Open { .. }
                    | Effect::Save(..)
                    | Effect::Rename { .. }
                    | Effect::Start(
                        _,
                        Task::ListDir { .. }
                        | Task::Project { .. }
                        | Task::Stat(_)
                        | Task::Load { .. }
                        | Task::Reload { .. }
                        | Task::Git { .. }
                        | Task::Compare { .. }
                        | Task::CompareFolders { .. }
                        | Task::Typeset { .. }
                        | Task::Create { .. }
                        | Task::Trash(_),
                    ) if self.hold => self.held.push(effect),
                    Effect::Open { .. }
                    | Effect::Save(..)
                    | Effect::Rename { .. }
                    | Effect::Start(
                        _,
                        Task::ListDir { .. }
                        | Task::Project { .. }
                        | Task::Git { .. }
                        | Task::Create { .. }
                        | Task::Trash(_)
                        | Task::Stat(_)
                        | Task::Load { .. }
                        | Task::Reload { .. }
                        | Task::Compare { .. }
                        | Task::CompareFolders { .. }
                        | Task::Typeset { .. },
                    ) => self.answer(effect),
                    Effect::Cancel(gone) => {
                        let is_gone =
                            |e: &Effect| matches!(e, Effect::Timer { request, .. } if *request == gone);
                        self.effects.retain(|e| !is_gone(e));
                        self.effects.push(effect);
                    }
                    other => self.effects.push(other),
                }
            }
        }
    }

    fn note_share(&mut self, effect: &Effect) {
        let shown = format!("{effect:?}");
        let names_share = shown.contains("\"//") || shown.contains(r#""\\\\"#);
        if names_share && !matches!(effect, Effect::Remember { .. }) {
            self.shares.push(shown);
        }
    }

    /// 今待たせている頼みごとにだけ返事をする。その返事から出た頼みごとは、また待たせる。
    pub fn reply_once(&mut self) {
        for effect in std::mem::take(&mut self.held) {
            self.answer(effect);
        }
        self.run_effects();
    }

    /// 待たせていた頼みごとに、古い順に返事をする。
    pub fn reply(&mut self) {
        self.hold = false;
        self.reply_once();
    }

    fn answer(&mut self, effect: Effect) {
        let event = match effect {
            Effect::Open { request, path } => HostEvent::Opened(request, self.load(&path)),
            Effect::Save(request, save) => {
                let now = self.files.get(&save.path).map(|f| f.stamp);
                let clear = match save.guard {
                    SaveGuard::Unchanged(stamp) => now.is_none_or(|n| n == stamp),
                    SaveGuard::Absent => now.is_none(),
                    SaveGuard::Overwrite => true,
                };
                let result = if self.is_disk_full {
                    Err(SaveError::Other("The disk is full".into()))
                } else if clear {
                    let stamp =
                        self.put(save.path, save.text.to_string().replace('\n', save.line_ending.as_str()));
                    Ok(SavedFile { stamp })
                } else {
                    Err(SaveError::Conflict)
                };
                HostEvent::Saved(request, result)
            }
            Effect::Rename { request, from, mut to } => {
                // 本物と同じに、あるフォルダへはその中に入る
                if self.files.keys().any(|p| *p != to && p.starts_with(&to))
                    && let Some(name) = from.file_name()
                {
                    to.push(name);
                }
                let result = if self.files.contains_key(&to) {
                    Err(format!("File already exists: {}", to.display()))
                } else {
                    let moved: Vec<_> = self.files.extract_if(.., |p, _| p.starts_with(&from)).collect();
                    let new = |p: &Path| p.strip_prefix(&from).map_or(to.clone(), |r| to.join(r));
                    self.files.extend(moved.iter().map(|(p, f)| (new(p), f.clone())));
                    let moved = !moved.is_empty();
                    Ok(Renamed { path: to, moved })
                };
                HostEvent::Renamed(request, result)
            }
            Effect::Start(request, Task::ListDir { dir, is_chosen: false })
                if self.far.iter().any(|far| dir.starts_with(far)) =>
            {
                HostEvent::Reply { request, reply: Reply::Withheld, done: true }
            }
            Effect::Start(request, Task::ListDir { dir, .. }) => {
                let names = self.files.keys().filter_map(|p| p.strip_prefix(&dir).ok());
                let mut entries: Vec<_> = names
                    .filter_map(|p| {
                        let name = p.components().next()?.as_os_str().to_string_lossy().into_owned();
                        Some(DirEntry { name, is_dir: p.components().count() > 1 })
                    })
                    .collect();
                entries.dedup();
                HostEvent::Reply { request, reply: Reply::Entries(entries), done: true }
            }
            Effect::Start(request, Task::Create { path, is_dir }) => {
                let reply = if self.files.keys().any(|p| p.starts_with(&path)) {
                    Err(format!("File already exists: {}", path.display()))
                } else {
                    // フォルダは、中のファイルでしか表せない
                    self.put(if is_dir { path.join("empty") } else { path.clone() }, String::new());
                    Ok(path)
                };
                HostEvent::Reply { request, reply: Reply::Done(reply), done: true }
            }
            Effect::Start(request, Task::Trash(path)) => {
                self.files.retain(|p, _| !p.starts_with(&path));
                HostEvent::Reply { request, reply: Reply::Done(Ok(path)), done: true }
            }
            Effect::Start(request, Task::Stat(paths)) => {
                let is_dir = |path: &PathBuf| self.files.keys().any(|p| p.starts_with(path));
                let state = |path| match self.files.get(path) {
                    Some(file) => FileState::Present(file.stamp),
                    None if is_dir(path) => FileState::Folder,
                    None => FileState::Missing,
                };
                let states = paths.iter().map(state).collect();
                HostEvent::Reply { request, reply: Reply::States(states), done: true }
            }
            Effect::Start(request, Task::Typeset { manuscript, ink, dir, drawings }) => {
                let mut reply = Reply::Typeset { sheet: Box::default(), drawings: drawings.clone() };
                let document = match manuscript {
                    Manuscript::Text(text, Format::Markdown) => Some(markdown::parse(text.to_string())),
                    Manuscript::Text(text, Format::Html) => Some(html::parse(text.to_string())),
                    Manuscript::Talk(talk) => {
                        Some(agent::document(&talk, &|text| markdown::parse(text.to_owned())))
                    }
                    Manuscript::Text(text, Format::Text) => {
                        let sheet = Sheet::plain(text.to_string()).into();
                        reply = Reply::Typeset { sheet, drawings: drawings.clone() };
                        None
                    }
                };
                if let Some(document) = document {
                    let mut show = |sheet: Sheet, drawings, _| {
                        reply = Reply::Typeset { sheet: sheet.into(), drawings: Arc::new(drawings) };
                    };
                    let shelf = Shelf { files: &self.files, dir };
                    let tools = Tools { draw: &Boxes, fetch: &shelf };
                    typeset_with_drawings(document, &drawings, &ink, &tools, &|| false, &mut show);
                }
                HostEvent::Reply { request, reply, done: true }
            }
            Effect::Start(request, Task::Compare { old, new, options }) => {
                let found = Comparison::new(&old, &new, options, &|| false).ok_or("stopped".to_owned());
                HostEvent::Reply { request, reply: Reply::Compared(found), done: true }
            }
            Effect::Start(request, Task::CompareFolders { old, new }) => {
                let found = self.compare_folders(&old, &new);
                HostEvent::Reply { request, reply: Reply::Folders(Ok(found)), done: true }
            }
            Effect::Start(request, Task::Load { path }) => {
                let reply = Reply::Loaded(self.load(&path));
                HostEvent::Reply { request, reply, done: true }
            }
            Effect::Start(request, Task::Reload { path, basis }) => {
                let read =
                    self.load(&path).map(|file| file.map(|content| Revision::new(basis, content).into()));
                HostEvent::Reply { request, reply: Reply::Reloaded(read), done: true }
            }
            Effect::Start(request, Task::Git { root, is_trusted, operation }) => {
                if !operation.is_read() {
                    self.git_wrote.push(root);
                }
                let reply = self.git.as_mut().map_or(Err("No git".into()), |git| git(&operation, is_trusted));
                HostEvent::Reply { request, reply: Reply::Git(reply), done: true }
            }
            Effect::Start(request, Task::Project { dir }) => {
                let inner = self.inner_tree.clone().filter(|inner| dir.starts_with(inner));
                // `root()` の外は、どの作業ツリーにも入っていない
                let is_inside = dir.starts_with(root());
                let root = inner.unwrap_or_else(|| if is_inside { root() } else { dir });
                let git_dir = self.git.as_ref().filter(|_| is_inside).map(|_| root.join(".git"));
                let project = Project { root, git_dir, head: self.head.clone() };
                HostEvent::Reply { request, reply: Reply::Project(project), done: true }
            }
            _ => return,
        };
        let _ = self.editor.handle(Input::Host(event), &mut self.host);
    }

    fn compare_folders(&self, old: &Path, new: &Path) -> FolderComparison {
        let list = |dir: &Path| -> BTreeMap<String, &str> {
            let below = self.files.iter().filter_map(|(p, f)| Some((p.strip_prefix(dir).ok()?, f)));
            below.map(|(p, f)| (p.to_string_lossy().replace('\\', "/"), f.content.as_str())).collect()
        };
        let (a, b) = (list(old), list(new));
        let names: BTreeSet<_> = a.keys().chain(b.keys()).collect();
        let likeness = |name: &String| match (a.get(name), b.get(name)) {
            (Some(x), Some(y)) if x == y => Likeness::Same,
            (Some(_), Some(_)) => Likeness::Differs,
            (Some(_), None) => Likeness::OnlyOld,
            (None, _) => Likeness::OnlyNew,
        };
        let files = names.into_iter().map(|name| (name.clone(), likeness(name))).collect();
        FolderComparison { files, is_cut: false }
    }

    fn load(&self, path: &Path) -> Result<LoadedFile, OpenError> {
        if self.unreadable.contains(path) {
            return Err(OpenError::Other("in use".into()));
        }
        let is_dir = || self.files.keys().any(|p| p.starts_with(path));
        let file = self.files.get(path);
        let file = file.ok_or_else(|| if is_dir() { OpenError::IsDirectory } else { OpenError::NotFound })?;
        Ok(LoadedFile {
            content: file.content.clone(),
            encoding: "utf-8".into(),
            stamp: file.stamp,
            lossy: self.lossy.contains(path),
            read_only: self.locked.contains(path),
        })
    }
}

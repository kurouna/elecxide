//! Git の変更と履歴。見ているファイルの保管庫について見せる。
//!
//! 中身は、出ている間だけ裏で調べる。履歴は、今のコミットや追っているブランチが変わったときだけ調べ直す。

pub(in crate::commands) mod actions;

use std::collections::{HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use constants::git::{CHANGES_MAX, LOG_COUNT};
use git::{Change, Commit, Entry, FileChange, Operation, Status};
use style::Face;

use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::NONE;
use crate::commands::diff::ChangedFile;
use crate::commands::panels::git::actions::{Asked, Running, TRUST_COMMAND};
use crate::commands::panels::panel::{self, Body, ListSpec, PanelSpec};
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{Reply, Request, Task};
use crate::model::buffer::BufferId;
use crate::model::file_kind::FileKind;
use crate::model::layer::Layer;
use crate::model::listing::{More, Page, Role, Target, Thing};
use crate::outside::jobs::Receiver;
use crate::outside::lookup::Lookup;
use crate::window::layout::WindowId;
use crate::window::windows::Edge;

pub(in crate::commands) const LAYER: Layer = Layer("git-panel");

/// git の答えか、1 行で伝える失敗の理由。
type Answer<T> = Result<T, String>;

/// 保管庫に入っているかを尋ねる、フォルダの数。
const FOLDERS_MAX: usize = 16;

#[derive(Debug, Default)]
pub(crate) struct Git {
    /// 最後に見ていた保管庫。
    root: Option<PathBuf>,
    /// 頼まれて `root` を見せている間だけある。
    held: Option<Held>,
    /// 頼まれて、見せるものを探している所。
    seeking: Option<Seeking>,
    status: Lookup<Answer<Status>>,
    log: Lookup<Answer<Vec<Commit>>>,
    /// 開いたコミットで変わったファイル。コミットの中身は変わらないので、調べ直さない。履歴から外れたら忘れる。
    files: Lookup<Answer<Vec<FileChange>>, (PathBuf, String)>,
    /// 走っている、保管庫を変える操作。
    pub(super) running: Option<Running>,
    /// 待っている差分。
    pub(super) diff: Option<Asked>,
    /// 選んでおく項目の番号。
    at: Option<usize>,
    pub(super) version: u64,
}

/// 見ているファイルのものでない保管庫を、頼まれて見せている。本文で別のファイルへ移るか、サイドバーを閉じるまでのこと。
///
/// いつまでも留めると、戻ったつもりで、別の保管庫に記録してしまう。
#[derive(Debug)]
struct Held {
    window: WindowId,
    /// 頼んだときに見ていたファイル。
    file: Option<PathBuf>,
}

/// 保管庫に入っているかを、フォルダごとに尋ねている所。
#[derive(Debug)]
struct Seeking {
    request: Request,
    /// 頼んだときに選んでいたペイン。
    from: BufferId,
    /// まだ尋ねていないフォルダ。
    rest: VecDeque<PathBuf>,
}

impl Git {
    /// 読み直した履歴に無いコミットと、読めなかったコミットの答えを忘れる。
    fn keep_files_of(&mut self, request: Request, commits: &[Commit]) {
        let Some(root) = self.log.asked_for(request).cloned() else { return };
        self.files
            .keep(|(of, id), files| of != &root || files.is_ok() && commits.iter().any(|c| c.id == *id));
    }
}

/// 1 行。どの保管庫のものかを持つので、後から見ている保管庫が替わっても、別のものに手を付けない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GitRow {
    pub root: PathBuf,
    pub item: GitItem,
}

/// パスは `root` からの、`/` 区切りのもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum GitItem {
    /// 今のブランチの行。
    Repository,
    Changes,
    History,
    Commit(String),
    File {
        /// 無ければ、まだ記録していない変更。
        commit: Option<String>,
        path: String,
        change: Change,
        /// 名前を変える前のもの。
        from: Option<String>,
    },
}

impl GitRow {
    /// OS の書き方のパスにする。
    pub fn full(&self, path: &str) -> PathBuf {
        paths::clean(&self.root.join(path))
    }
}

impl Thing for GitRow {
    fn choose(&self, c: &mut Context<'_>, stay: bool) -> CommandResult {
        actions::choose(c, self, stay)
    }

    fn path(&self) -> Option<PathBuf> {
        match &self.item {
            GitItem::Repository => Some(self.root.clone()),
            GitItem::File { commit: None, path, .. } => Some(self.full(path)),
            _ => None,
        }
    }
}

pub(in crate::commands) const GIT: PanelSpec = PanelSpec {
    name: "git",
    title: "Git",
    edge: Edge::Left,
    body: Body::List(ListSpec {
        layer: Some(LAYER),
        stamp: |e| {
            let git = &e.features.git;
            let shown = u64::from(e.windows.target_view().buffer.0);
            let known = [git.status.version, git.log.version, git.files.version, e.projects.version];
            let doubts = [git.status.doubts, git.log.doubts, git.version, shown];
            // 保存し直すと、同じバッファでも別の所のファイルになる。`find_repository` の見るものを、すべて入れる
            let mut place = DefaultHasher::new();
            (e.dir_shown(), e.file_shown()).hash(&mut place);
            [&known[..], &doubts, &[place.finish()]].concat()
        },
        build,
        follow: |e, _| e.features.git.at,
    }),
};

pub(in crate::commands) const COMMANDS: &[CommandSpec] =
    &[CommandSpec::new("toggle-git-sidebar", "Show or hide the Git changes and history", NONE, |c| {
        panel::toggle(c, &GIT)
    })];

fn build(e: &mut Editor) -> Page {
    e.features.git.at = None;
    let mut page = Page::default();
    let Some(root) = e.find_repository() else { return page.or_note("Not in a Git repository") };
    e.ask_status(&root);
    let status = match e.features.git.status.get(&root) {
        None => return page.or_note("Reading the repository…"),
        Some(Err(reason)) => {
            let reason = reason.clone();
            page.line(&reason, [(0..reason.len(), Face::Removed)], None);
            if !e.trusts(&root) {
                let buffer = e.windows.target_view().buffer;
                let target = Target::Command { name: TRUST_COMMAND, buffer };
                let hint = "Let Git run the programs named in its settings".to_owned();
                page.node("Trust this repository", [], target, More { hint, ..More::default() });
            }
            return page;
        }
        Some(Ok(status)) => status.clone(),
    };
    let mut builder = Builder { e, root, page };
    builder.branch(&status);
    builder.changes(&status.entries);
    builder.history(&status);
    builder.page
}

struct Builder<'a> {
    e: &'a mut Editor,
    root: PathBuf,
    page: Page,
}

impl Builder<'_> {
    fn target(&self, item: GitItem) -> Target {
        Target::own(GitRow { root: self.root.clone(), item })
    }

    fn branch(&mut self, status: &Status) {
        let name = status.branch.as_deref().unwrap_or("(no branch)");
        let count = |mark, n: usize| (n > 0).then(|| format!("{mark}{n}"));
        let counts = [count("↑", status.ahead), count("↓", status.behind)];
        let state = match &self.e.features.git.running {
            Some(running) => format!("{}…", running.label),
            None => counts.into_iter().flatten().collect::<Vec<_>>().join(" "),
        };
        let upstream = status.upstream.as_ref().map(|u| format!(" → {u}")).unwrap_or_default();
        let more = More {
            is_count: self.e.features.git.running.is_none() && !state.is_empty(),
            tail: Some((state, Face::Comment)),
            hint: format!("{}  {name}{upstream}", paths::abbreviate(&self.root, &self.e.env)),
            ..More::default()
        };
        self.page.node(name, [(0..name.len(), Face::Keyword)], self.target(GitItem::Repository), more);
    }

    /// 開け閉めできる見出し。開いているかを返す。
    fn section(&mut self, title: &str, tail: String, item: GitItem) -> bool {
        let target = self.target(item);
        let is_open = self.e.features.panels.is_open(&target, true);
        let more = More {
            is_open: Some(is_open),
            is_count: !tail.is_empty(),
            tail: Some((tail, Face::Comment)),
            role: Role::Heading,
            ..More::default()
        };
        self.page.node(title, [(0..title.len(), Face::Heading)], target, more);
        is_open
    }

    fn changes(&mut self, entries: &[Entry]) {
        if !self.section("Changes", entries.len().to_string(), GitItem::Changes) {
            return;
        }
        let shown = self.e.buffers[self.e.windows.target_view().buffer].path.clone();
        for entry in entries.iter().take(CHANGES_MAX) {
            let path = self.root.join(&entry.path);
            if shown.as_ref().is_some_and(|shown| paths::same_file(shown, &path, &self.e.env)) {
                self.e.features.git.at = Some(self.page.next_index());
            }
            self.file(1, None, &entry.path, entry.change, entry.from.clone());
        }
        self.rest(entries.len(), 1);
    }

    /// 多すぎて並べなかったファイルの数。
    fn rest(&mut self, files: usize, depth: usize) {
        if files > CHANGES_MAX {
            self.note(&format!("… and {} more", files - CHANGES_MAX), depth);
        }
    }

    fn history(&mut self, status: &Status) {
        if !self.section("History", String::new(), GitItem::History) {
            return;
        }
        if status.commit.is_none() {
            return self.note("No commits yet", 1);
        }
        self.e.ask_log(&self.root, status.upstream.is_some() && status.ahead > 0);
        let commits = match self.e.features.git.log.get(&self.root) {
            None => return self.note("Reading…", 1),
            Some(Err(reason)) => return self.note(&reason.clone(), 1),
            Some(Ok(commits)) => commits.clone(),
        };
        for commit in &commits {
            self.commit(commit);
        }
    }

    fn commit(&mut self, commit: &Commit) {
        let target = self.target(GitItem::Commit(commit.id.clone()));
        let is_open = self.e.features.panels.is_open(&target, false);
        let refs =
            if commit.refs.is_empty() { String::new() } else { format!(" ({})", commit.refs.join(", ")) };
        let more = More {
            depth: 1,
            is_open: Some(is_open),
            tail: Some((
                format!("{}{}", if commit.is_unsent { "↑ " } else { "" }, commit.short_age()),
                Face::Comment,
            )),
            hint: format!("{}{refs} {}, {}: {}", commit.short, commit.author, commit.age, commit.subject),
            ..More::default()
        };
        self.page.node(&commit.subject, [], target, more);
        if !is_open {
            return;
        }
        self.e.ask_files(&self.root, &commit.id);
        match self.e.features.git.files.get(&(self.root.clone(), commit.id.clone())).cloned() {
            None => self.note("Reading…", 2),
            Some(Err(reason)) => self.note(&reason, 2),
            Some(Ok(files)) => {
                for file in files.iter().take(CHANGES_MAX) {
                    self.file(2, Some(commit.id.clone()), &file.path, file.change, file.from.clone());
                }
                self.rest(files.len(), 2);
            }
        }
    }

    /// 名前を先に、フォルダを後に控えめに書く。狭くても、名前は見える。
    fn file(
        &mut self,
        depth: usize,
        commit: Option<String>,
        path: &str,
        change: Change,
        from: Option<String>,
    ) {
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        let text = if dir.is_empty() { name.to_owned() } else { format!("{name}  {dir}") };
        let was = from.as_ref().map(|from| format!(" (was {from})")).unwrap_or_default();
        let more = More {
            depth,
            tail: Some((change.letter().into(), face_of(change))),
            role: Role::File(FileKind::of(Path::new(path))),
            hint: format!("{}: {path}{was}", change.word()),
            ..More::default()
        };
        let target = self.target(GitItem::File { commit, path: path.into(), change, from });
        self.page.node(&text, [(name.len()..text.len(), Face::Comment)], target, more);
    }

    /// 深さ `depth` の項目の代わりに出す説明。
    fn note(&mut self, text: &str, depth: usize) {
        self.page.note(&format!("    {text}"), depth);
    }
}

fn face_of(change: Change) -> Face {
    match change {
        Change::Added | Change::Untracked => Face::Added,
        Change::Deleted | Change::Conflicted => Face::Removed,
        Change::Modified | Change::Renamed => Face::Modified,
    }
}

impl Editor {
    /// 見ているファイルの保管庫。ファイルでないものを見ていれば、前に見ていたもの。
    ///
    /// 記録したり送ったりする相手になるので、ファイルの保管庫が分からなければ、前のものを使わない。
    fn find_repository(&mut self) -> Option<PathBuf> {
        if self.holds_repository() {
            return self.features.git.root.clone();
        }
        self.features.git.held = None;
        let dir = self.dir_shown().to_owned();
        let has_file = self.file_shown().is_some();
        let found = self.projects.get(&*dir).map(|p| p.git_dir.as_ref().map(|_| p.root.clone()));
        let old = self.features.git.root.take();
        self.features.git.root = match found {
            _ if !has_file && old.is_some() => old,
            Some(root) => root,
            // 調べている間も、同じ保管庫の中にいることは分かる
            None => old.filter(|root| paths::below(&dir, root, &self.env).is_some()),
        };
        self.features.git.root.clone()
    }

    /// 頼まれた保管庫を、まだ見せているか。差分のように、ファイルでないものを本文に出しても、離れたことにはしない。
    fn holds_repository(&self) -> bool {
        let Some(held) = &self.features.git.held else { return false };
        let here = self.file_shown();
        self.features.panels.is_in(&GIT, held.window) && (here.is_none() || here == held.file.as_deref())
    }

    /// `files` の入っている保管庫のうち、初めのものを、サイドバーに見せる。見ているファイルのものでなくてもよい。
    pub(in crate::commands) fn show_repository_of(&mut self, files: &[PathBuf]) -> CommandResult {
        let mut known = HashSet::new();
        let near = files.iter().filter(|file| !paths::is_network(file));
        let dirs = near.map(|file| file.parent().unwrap_or(file)).filter(|dir| known.insert(*dir));
        // ほとんどは 1 つ目で見つかる。見つからないものを、いつまでも探さない
        let dirs: VecDeque<_> = dirs.take(FOLDERS_MAX).map(Path::to_owned).collect();
        if let Some(far) = files.first().filter(|_| dirs.is_empty()) {
            return Err(format!("Not opened: {}", far.display()));
        }
        self.seek_repository(dirs);
        Ok(())
    }

    /// `dirs` を前から順に調べる。
    fn seek_repository(&mut self, mut dirs: VecDeque<PathBuf>) {
        if let Some(before) = self.features.git.seeking.take() {
            self.cancel(before.request);
        }
        let Some(dir) = dirs.pop_front() else { return self.echo("Not in a Git repository") };
        let request = self.start(Task::Project { dir }, None, |e, answer, _| {
            let asked = e.features.git.seeking.take_if(|seeking| seeking.request == answer.request);
            let Some(Seeking { from, rest, .. }) = asked else { return };
            let Reply::Project(project) = answer.reply else { return };
            // 待つ間に、頼んだ所を離れていたら、もう要らない
            if !e.may_take_screen(from) {
                return;
            }
            if project.git_dir.is_none() {
                return e.seek_repository(rest);
            }
            e.open_panel(&GIT);
            let Some(window) = e.windows.focused_dock() else { return };
            let file = e.file_shown().map(Path::to_owned);
            e.features.git.root = Some(project.root);
            e.features.git.held = Some(Held { window, file });
            e.features.git.version += 1;
        });
        self.waits_for_conversion(request);
        self.features.git.seeking = Some(Seeking { request, from: self.view().buffer, rest: dirs });
    }

    fn file_shown(&self) -> Option<&Path> {
        self.buffers[self.windows.target_view().buffer].path.as_deref()
    }

    /// 出ているサイドバーの保管庫と、その様子。
    pub(super) fn repository(&self) -> Option<(&Path, Option<&Status>)> {
        let git = &self.features.git;
        let root = git.root.as_deref()?;
        Some((root, self.status_of(root)))
    }

    /// 様子が分からない訳。
    pub(super) fn why_unread(&self, root: &Path) -> String {
        match self.features.git.status.get(root) {
            Some(Err(reason)) => reason.clone(),
            _ => "Still reading the repository".into(),
        }
    }

    /// 調べてあれば、その保管庫の様子。
    pub(super) fn status_of(&self, root: &Path) -> Option<&Status> {
        self.features.git.status.get(root)?.as_ref().ok()
    }

    /// コミットか、まだ記録していない変更の、変わったファイル。調べてある分だけ。
    pub(in crate::commands) fn changed_files(&self, root: &Path, commit: Option<&str>) -> Vec<ChangedFile> {
        let file = |path: &String, change, from: &Option<String>| ChangedFile {
            root: root.to_owned(),
            commit: commit.map(str::to_owned),
            path: path.clone(),
            change,
            from: from.clone(),
        };
        match commit {
            None => {
                let entries = self.status_of(root).into_iter().flat_map(|status| &status.entries);
                entries.map(|e| file(&e.path, e.change, &e.from)).collect()
            }
            Some(commit) => {
                let files = self.features.git.files.get(&(root.to_owned(), commit.to_owned()));
                let files = files.into_iter().flatten().flatten();
                files.map(|f| file(&f.path, f.change, &f.from)).collect()
            }
        }
    }

    /// 使う人が信頼した保管庫か。
    pub(super) fn trusts(&self, root: &Path) -> bool {
        self.settings().trusted_repositories.iter().any(|t| paths::same_file(t, root, &self.env))
    }

    /// git を裏で動かす。
    pub(in crate::commands) fn start_git(
        &mut self,
        root: &Path,
        operation: Operation,
        receiver: Receiver,
    ) -> crate::event::Request {
        let is_trusted = self.trusts(root);
        self.start(Task::Git { root: root.to_owned(), is_trusted, operation }, None, receiver)
    }

    fn ask_status(&mut self, root: &Path) {
        if !self.features.git.status.wants(root) {
            return;
        }
        let request = self.start_git(root, Operation::Status, |e, answer, _| {
            let Reply::Git(output) = answer.reply else { return };
            let git = &mut e.features.git;
            let Some(root) = git.status.asked_for(answer.request).cloned() else { return };
            let status = output.map(|output| Status::parse(&output));
            let place = |s: Option<&Answer<Status>>| {
                let s = s?.as_ref().ok()?;
                Some((s.commit.clone(), s.branch.clone(), s.upstream.clone(), s.ahead, s.behind))
            };
            if place(git.status.get(&root)) != place(Some(&status)) {
                git.log.doubt();
            }
            git.status.answered(answer.request, status);
        });
        self.features.git.status.asked(root.to_owned(), request);
    }

    fn ask_log(&mut self, root: &Path, has_unsent: bool) {
        if self.features.git.log.wants(root) {
            let request =
                self.start_git(root, Operation::Log { count: LOG_COUNT, has_unsent }, |e, answer, _| {
                    if let Reply::Git(output) = answer.reply {
                        let commits = output.map(|output| git::commits(&output));
                        e.features.git.keep_files_of(answer.request, commits.as_deref().unwrap_or_default());
                        e.features.git.log.answered(answer.request, commits);
                    }
                });
            self.features.git.log.asked(root.to_owned(), request);
        }
    }

    fn ask_files(&mut self, root: &Path, commit: &str) {
        let key = (root.to_owned(), commit.to_owned());
        if self.features.git.files.wants(&key) {
            let operation = Operation::Files { commit: commit.into() };
            let request = self.start_git(root, operation, |e, answer, _| {
                if let Reply::Git(output) = answer.reply {
                    let files = output.map(|output| git::file_changes(&output));
                    e.features.git.files.answered(answer.request, files);
                }
            });
            self.features.git.files.asked(key, request);
        }
    }

    /// 変更を調べ直す。履歴は、要ることが分かったら調べ直す。
    pub(crate) fn doubt_changes(&mut self) {
        self.features.git.status.doubt();
    }

    /// 印を付けただけのときなど、変わったことが様子からは分からない履歴も調べ直す。
    pub(super) fn doubt_history(&mut self) {
        self.features.git.status.doubt();
        self.features.git.log.doubt();
    }
}

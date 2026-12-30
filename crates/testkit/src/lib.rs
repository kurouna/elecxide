//! `Editor` を、画面もディスクも無しで動かす。
//!
//! 本文は `あ|い` のように書く。`|` がカーソル、`¦` が選択のもう一方の端。

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use compare::Comparison;
use document::{Draw, Fault, Fetch, Figure, Ink, Picture, Tools, Unseen, typeset_with_drawings};
use editor::{
    Cells, Chord, DateTime, DirEntry, Editor, Effect, Environment, FileStamp, FileState, FolderComparison,
    Format, Frame, Handled, Host, HostEvent, Input, Keymaps, Likeness, LoadedFile, Manuscript, OpenError,
    Project, Renamed, Reply, Request, SaveError, SaveGuard, SavedFile, Sheet, Task, TextMeasure, WindowId,
};
use settings::Settings;
use text::LineEnding;

pub const DEFAULT_KEYMAP: &str = include_str!("../../../assets/keymaps/default.json");

/// 試験の時計。
const NOW: DateTime = DateTime { year: 2026, month: 3, day: 4, hour: 5, minute: 6, second: 7 };

pub struct FakeHost {
    pub clipboard: Option<String>,
    /// `set_clipboard` で最後に入ったもの。
    ours: Option<String>,
    pub now: DateTime,
    pub seed: u64,
    measure: Cells,
}

impl Default for FakeHost {
    fn default() -> Self {
        Self { clipboard: None, ours: None, now: NOW, seed: 0, measure: Cells { tab_width: 4 } }
    }
}

impl TextMeasure for FakeHost {
    fn x_at(&self, line: &str, byte: usize) -> f32 {
        self.measure.x_at(line, byte)
    }

    fn width(&self, line: &str) -> f32 {
        self.measure.width(line)
    }

    fn span(&self, line: &str, range: Range<usize>) -> (f32, f32) {
        self.measure.span(line, range)
    }

    fn byte_at(&self, line: &str, x: f32) -> usize {
        self.measure.byte_at(line, x)
    }

    /// `WIDE_FONT` なら、どの文字も倍の幅にする。
    fn in_fonts(&self, families: &[String]) -> Option<Rc<dyn TextMeasure>> {
        (families == [WIDE_FONT]).then(|| Rc::new(Doubled(self.measure)) as Rc<dyn TextMeasure>)
    }
}

pub const WIDE_FONT: &str = "Beta Mono";

struct Doubled(Cells);

impl TextMeasure for Doubled {
    fn x_at(&self, line: &str, byte: usize) -> f32 {
        self.0.x_at(line, byte) * 2.
    }

    fn width(&self, line: &str) -> f32 {
        self.0.width(line) * 2.
    }

    fn span(&self, line: &str, range: Range<usize>) -> (f32, f32) {
        let (left, right) = self.0.span(line, range);
        (left * 2., right * 2.)
    }

    fn byte_at(&self, line: &str, x: f32) -> usize {
        self.0.byte_at(line, x / 2.)
    }
}

impl Host for FakeHost {
    fn clipboard(&mut self) -> Option<String> {
        self.clipboard.clone().filter(|text| self.ours.as_ref() != Some(text))
    }

    fn set_clipboard(&mut self, text: &str) {
        self.clipboard = Some(text.to_owned());
        self.ours = self.clipboard.clone();
    }

    fn now(&self) -> DateTime {
        self.now
    }

    fn seed(&self) -> u64 {
        self.seed
    }
}

#[derive(Clone, Debug)]
pub struct FakeFile {
    pub content: String,
    pub stamp: FileStamp,
}

pub struct Harness {
    pub editor: Editor,
    pub host: FakeHost,
    pub files: BTreeMap<PathBuf, FakeFile>,
    /// 立てている間、頼みごとに返事をしない。返すのは `reply`。
    pub hold: bool,
    pub held: Vec<Effect>,
    /// ファイル以外の頼みごと。
    pub effects: Vec<Effect>,
    /// ネットワークの上のパスに触る頼みごと。
    pub shares: Vec<String>,
    /// どのフォルダも、ここにいる作業ツリーとする。
    pub head: Option<git::Head>,
    /// git の代わり。頼まれたことと、信頼した保管庫かを受け取る。
    pub git: Option<Box<FakeGit>>,
    /// `root()` の中にある、別の作業ツリー。
    pub inner_tree: Option<PathBuf>,
    /// 保管庫を変える操作を頼まれた作業ツリー。
    pub git_wrote: Vec<PathBuf>,
    /// 読めないファイルと、書き込めないファイル。
    pub unreadable: BTreeSet<PathBuf>,
    pub locked: BTreeSet<PathBuf>,
    clock: u64,
}

pub type FakeGit = dyn FnMut(&git::Operation, bool) -> Result<String, String>;

/// 試験のファイルを置くフォルダ。
pub fn root() -> PathBuf {
    if cfg!(windows) { r"C:\work".into() } else { "/work".into() }
}

/// Markdown のプレビューに出るはずの文字。
pub fn read_markdown(source: &str) -> String {
    document::typeset(&markdown::parse(source.to_owned())).text
}

impl Default for Harness {
    fn default() -> Self {
        Self::with_settings(Settings::default())
    }
}

impl Harness {
    pub fn with_settings(settings: Settings) -> Self {
        let env = Environment {
            home: root().join("home"),
            current_dir: root(),
            config_dir: root().join("config"),
            line_ending: LineEnding::Lf,
            ignore_path_case: cfg!(windows),
            fonts: vec!["Alpha Mono".into(), WIDE_FONT.into()],
        };
        let keymaps = Keymaps::from_json(DEFAULT_KEYMAP).expect("default keymap");
        let measure = Cells { tab_width: settings.tab_width };
        Self {
            editor: Editor::new(settings, env, keymaps),
            host: FakeHost { measure, ..FakeHost::default() },
            files: BTreeMap::new(),
            hold: false,
            held: Vec::new(),
            effects: Vec::new(),
            shares: Vec::new(),
            head: None,
            git: None,
            inner_tree: None,
            git_wrote: Vec::new(),
            unreadable: BTreeSet::new(),
            locked: BTreeSet::new(),
            clock: 0,
        }
    }

    /// `test.txt` を開いた状態から始める。
    pub fn new(marked: &str) -> Self {
        let mut h = Self::default();
        h.open("test.txt", marked);
        h
    }

    pub fn open(&mut self, name: &str, marked: &str) {
        let cursor = marked.replace('¦', "").find('|');
        let mark = marked.replace('|', "").find('¦');
        self.write(name, &marked.replace(['|', '¦'], ""));
        self.editor.open(root().join(name));
        self.run_effects();
        self.editor.select(mark, cursor.unwrap_or(0), &mut self.host);
    }

    /// ディスク上のファイルを外から書き換える。
    pub fn write(&mut self, name: &str, content: &str) {
        let path = root().join(name);
        self.put(path, content.to_owned());
    }

    fn put(&mut self, path: PathBuf, content: String) -> FileStamp {
        self.clock += 1;
        let modified = Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(self.clock));
        let stamp = FileStamp { modified, len: content.len() as u64 };
        self.files.insert(path, FakeFile { content, stamp });
        stamp
    }

    pub fn disk(&self, name: &str) -> &str {
        self.files.get(&root().join(name)).map_or("(none)", |f| &f.content)
    }

    pub fn send(&mut self, input: Input) -> Handled {
        let handled = self.editor.handle(input, &mut self.host);
        self.run_effects();
        handled
    }

    /// キー列を打つ。割り当ての無い文字は、続けて文字として届く。
    pub fn keys(&mut self, keys: &str) -> &mut Self {
        for chord in Chord::parse_sequence(keys).unwrap_or_else(|| panic!("bad keys {keys:?}")) {
            self.press(chord);
        }
        self
    }

    fn press(&mut self, chord: Chord) {
        if self.send(Input::Key(chord)) == Handled::No
            && let Some(c) = chord.printable()
        {
            let _ = self.send(Input::Text(c.to_string()));
        }
    }

    /// キーボードから 1 文字ずつ打つ。
    pub fn type_text(&mut self, s: &str) -> &mut Self {
        for c in s.chars() {
            self.press(Chord::plain(editor::Key::Char(c)));
        }
        self
    }

    /// `M-x` で実行する。
    pub fn command(&mut self, name: &str) -> &mut Self {
        self.editor.execute(name, None, Vec::new(), &mut self.host);
        self.run_effects();
        self
    }

    /// 引数を渡して実行する。
    pub fn execute(&mut self, name: &str, args: &[&str]) -> &mut Self {
        let args = args.iter().map(|&a| a.to_owned()).collect();
        self.editor.execute(name, None, args, &mut self.host);
        self.run_effects();
        self
    }

    /// 待っている時間をすべて経たせる。
    pub fn elapse(&mut self) {
        let is_timer = |e: &mut Effect| matches!(e, Effect::Timer { .. });
        for effect in self.effects.extract_if(.., is_timer).collect::<Vec<_>>() {
            if let Effect::Timer { request, .. } = effect {
                self.answer_to(request, Reply::Elapsed, true);
            }
        }
    }

    /// `request` に返事をする。続きがあるなら `done` は `false`。
    pub fn answer_to(&mut self, request: Request, reply: Reply, done: bool) {
        let _ = self.send(Input::Host(HostEvent::Reply { request, reply, done }));
    }

    pub fn message(&self) -> &str {
        self.editor.message().unwrap_or_default()
    }

    pub fn text(&self) -> String {
        self.editor.buffer().text().to_string()
    }

    /// 本文に、カーソルと選択の端の印を付けたもの。
    pub fn state(&self) -> String {
        let view = self.editor.view();
        let mut s = self.text();
        let mark = view.mark().filter(|_| view.is_mark_active());
        let mut marks = vec![(view.cursor(), '|')];
        marks.extend(mark.map(|m| (m, '¦')));
        marks.sort_unstable();
        marks.into_iter().rev().for_each(|(at, c)| s.insert(at, c));
        s
    }

    pub fn frame(&self) -> Frame {
        self.editor.frame(&self.host)
    }

    pub fn window(&self) -> WindowId {
        self.editor.windows().focus()
    }

    /// `editor` を直に触った後の頼みごとを片付ける。
    pub fn settle(&mut self) {
        self.run_effects();
    }

    // --- 頼みごと ---

    fn run_effects(&mut self) {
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
                        | Task::Git { .. }
                        | Task::Compare { .. }
                        | Task::CompareFolders { .. }
                        | Task::Typeset { .. },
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
                let result = if clear {
                    let stamp =
                        self.put(save.path, save.text.to_string().replace('\n', save.line_ending.as_str()));
                    Ok(SavedFile { stamp })
                } else {
                    Err(SaveError::Conflict)
                };
                HostEvent::Saved(request, result)
            }
            Effect::Rename { request, from, to } => {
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
            Effect::Start(request, Task::ListDir { dir }) => {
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
                let found = Comparison::new(&old, &new, options, &|| false);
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
            Effect::Start(request, Task::Git { root, is_trusted, operation }) => {
                if !operation.is_read() {
                    self.git_wrote.push(root);
                }
                let reply = self.git.as_mut().map_or(Err("No git".into()), |git| git(&operation, is_trusted));
                HostEvent::Reply { request, reply: Reply::Git(reply), done: true }
            }
            Effect::Start(request, Task::Project { dir }) => {
                let inner = self.inner_tree.clone().filter(|inner| dir.starts_with(inner));
                let root = inner.unwrap_or_else(root);
                let git_dir = self.git.as_ref().map(|_| root.join(".git"));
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
            lossy: false,
            read_only: self.locked.contains(path),
        })
    }

    pub fn has_quit(&self) -> bool {
        self.effects.iter().any(|e| matches!(e, Effect::Quit))
    }
}

/// `前 => キー => 後` をまとめて確かめる。
#[track_caller]
pub fn check(before: &str, keys: &str, after: &str) {
    let mut h = Harness::new(before);
    h.keys(keys);
    assert_eq!(h.state(), after, "{before:?} で {keys}");
}

/// 図を描く道具の代わり。`box` という言葉の `幅x高さ` を、その大きさの絵にする。
pub struct Boxes;

impl Draw for Boxes {
    fn knows(&self, language: &str) -> bool {
        language == "box"
    }

    fn draw(&self, _: &str, source: &str, _: &Ink) -> Result<Picture, Fault> {
        boxed(source)
    }
}

fn boxed(source: &str) -> Result<Picture, Fault> {
    let size = source.trim().split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
    let (width, height): (u32, u32) = size.ok_or_else(|| Fault::Source(format!("not a box: {source}")))?;
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\"/>");
    Picture::read(svg.as_bytes()).ok_or_else(|| Fault::Engine("empty".into()))
}

/// 画像のファイルの代わり。`Boxes` と同じ書き方の中身を、その大きさの絵にする。
struct Shelf<'a> {
    files: &'a BTreeMap<PathBuf, FakeFile>,
    dir: Option<PathBuf>,
}

impl Fetch for Shelf<'_> {
    fn fetch(&self, source: &str, _: Option<&Figure>) -> Figure {
        let found = |path| self.files.get(&path).and_then(|f| boxed(&f.content).ok());
        let shown = match editor::linked_file(source, self.dir.as_deref()) {
            Some(path) => {
                found(path).map(Arc::new).ok_or_else(|| Unseen::Broken(format!("Cannot find {source}")))
            }
            None => Err(Unseen::Elsewhere),
        };
        Figure { file: None, shown }
    }
}

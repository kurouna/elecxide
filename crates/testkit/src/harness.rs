//! `Editor` と、それに打つキー。

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::LazyLock;

use editor::{
    Chord, Editor, Effect, Environment, FileStamp, Frame, Handled, HostEvent, Input, Keymaps, Reply, Request,
    WindowId,
};
use settings::Settings;
use text::LineEnding;

use crate::host::WIDE_FONT;
use crate::{DEFAULT_KEYMAP, FakeHost, root};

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
    /// ネットワークの上へのリンク。
    pub far: Vec<PathBuf>,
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
    /// 読めないバイトのあるファイル。
    pub lossy: BTreeSet<PathBuf>,
    /// 立てている間、どの保存も失敗する。
    pub is_disk_full: bool,
    clock: u64,
}

pub type FakeGit = dyn FnMut(&git::Operation, bool) -> Result<String, String>;

impl Default for Harness {
    fn default() -> Self {
        Self::with_settings(Settings::default())
    }
}

impl Harness {
    pub fn with_settings(settings: Settings) -> Self {
        Self::with_environment(settings, |_| {})
    }

    /// 起動のしかたを `change` で替えて始める。
    pub fn with_environment(settings: Settings, change: impl FnOnce(&mut Environment)) -> Self {
        let mut env = Environment {
            home: root().join("home"),
            current_dir: root(),
            config_dir: root().join("config"),
            mozc: None,
            notices: Some(root().join("NOTICES")),
            has_tray: false,
            line_ending: LineEnding::Lf,
            ignore_path_case: cfg!(windows),
            fonts: vec!["Alpha Mono".into(), WIDE_FONT.into()],
        };
        change(&mut env);
        /// 読むのに、ほかの支度のすべてより長くかかる。
        static KEYMAPS: LazyLock<Keymaps> =
            LazyLock::new(|| Keymaps::from_json(DEFAULT_KEYMAP).expect("default keymap"));
        let keymaps = KEYMAPS.clone();
        let host = FakeHost::new(settings.tab_width);
        Self {
            editor: Editor::new(settings, env, keymaps),
            host,
            files: BTreeMap::new(),
            hold: false,
            far: Vec::new(),
            held: Vec::new(),
            effects: Vec::new(),
            shares: Vec::new(),
            head: None,
            git: None,
            inner_tree: None,
            git_wrote: Vec::new(),
            unreadable: BTreeSet::new(),
            locked: BTreeSet::new(),
            lossy: BTreeSet::new(),
            is_disk_full: false,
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

    /// ほかのプログラムが消したことにする。
    pub fn remove(&mut self, name: &str) {
        self.files.remove(&root().join(name));
    }

    pub(crate) fn put(&mut self, path: PathBuf, content: String) -> FileStamp {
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

    pub fn has_quit(&self) -> bool {
        self.effects.iter().any(|e| matches!(e, Effect::Quit))
    }
}

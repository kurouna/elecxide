//! コマンド。分野ごとのモジュールが表 `COMMANDS` を持ち、`Catalog` が束ねる。

mod about;
mod agent;
mod answer;
mod calc;
mod diff;
mod expansion;
mod files;
mod find;
mod font;
mod history;
mod info;
mod japanese;
mod language;
mod lists;
mod macros;
mod minibuffer;
mod misc;
mod panels;
mod plugins;
mod preview;
mod prompt;
mod settings;
mod shell;
mod text;
mod translation;
mod window;

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::Path;

use self::text::{completion, indent, kill};
use files::project;
use find::{candidates, grep, occur};
use lists::{apropos, bookmark, buffer_menu};
use panels::{
    git as git_panel, git::actions as git_actions, outline, panel, settings_panel, tree, workspace,
};
use shell::{interactive, once};

use crate::command::{CommandSpec, Traits};
use crate::environment::Environment;
use crate::event::Request;
use crate::input::keys::{Chord, Key};
use crate::model::buffer::BufferId;
use crate::model::buffers::Buffers;
use crate::model::layer::Layer;
use crate::search::sweep::Sweep;

pub(crate) use self::expansion::Expansion;
pub use self::preview::linked_file;
pub(crate) use self::text::typing::SELF_INSERT;
pub(crate) use panels::panel::{LAYER as PANEL_LAYER, WIDTHS as PANEL_WIDTHS};

pub(crate) const NO_REGION: &str = "The mark is not set now, or the region is empty.";

/// 途中の操作をやめるキー。開いている途中やキー列の途中など、割り当てを引けない所でも効く。
pub const QUIT_KEY: Chord = Chord { ctrl: true, ..Chord::plain(Key::Char('g')) };

const NONE: Traits = Traits::empty();
const FIELD: Traits = Traits::FIELD;
const EDITS: Traits = Traits::EDITS;
const EDITS_FIELD: Traits = EDITS.union(FIELD);
const KILLS: Traits = EDITS_FIELD.union(Traits::KILLS);
const VERTICAL: Traits = Traits::VERTICAL;
const TRANSPARENT: Traits = Traits::TRANSPARENT;
const PREFIX_EDITS: Traits = Traits::PREFIX_EDITS;
const REGION: Traits = Traits::REGION;
const EDITS_REGION: Traits = EDITS.union(REGION);
const INTERNAL: Traits = TRANSPARENT.union(Traits::INTERNAL);
const WINDOWS: Traits = Traits::WINDOWS;
const TEXT: Traits = Traits::TEXT;
const LAYOUT: Traits = WINDOWS.union(TEXT);

const BUILT_IN: &[&[&[CommandSpec]]] = &[
    agent::COMMANDS,
    text::COMMANDS,
    calc::COMMANDS,
    diff::COMMANDS,
    find::COMMANDS,
    lists::COMMANDS,
    panels::COMMANDS,
    &[plugins::COMMANDS],
    preview::COMMANDS,
    files::COMMANDS,
    japanese::COMMANDS,
    shell::COMMANDS,
    translation::COMMANDS,
    &[
        about::COMMANDS,
        expansion::COMMANDS,
        font::COMMANDS,
        info::COMMANDS,
        macros::COMMANDS,
        minibuffer::COMMANDS,
        misc::COMMANDS,
        language::MODES,
        language::COMMANDS,
        window::COMMANDS,
    ],
];

/// コマンドどうしの間で覚えておくこと。中身は、それぞれのファイルだけが触る。`pub(crate)` のものは、口になる関数だけを外に見せる。
#[derive(Debug, Default)]
pub(crate) struct Features {
    agent: agent::Conversations,
    agent_past: agent::PastTalks,
    calc: calc::Calc,
    candidates: candidates::Candidates,
    dabbrev: Option<completion::Dabbrev>,
    diff: diff::Diff,
    /// `expand-region` で広げる前の範囲。続けて使う間だけ有効。
    expanded: Vec<Range<usize>>,
    /// 前に出した、ファイルを選ぶ OS の画面と、それで保存するバッファ。
    dialog: Option<(Request, Option<BufferId>)>,
    git: git_panel::Git,
    settings_panel: settings_panel::SettingsPanel,
    grep: grep::Grep,
    exports: preview::Exports,
    /// 前に検索した文字と、正規表現か。
    last_search: (String, bool),
    panels: panel::Panels,
    tree: tree::Tree,
    workspace: workspace::Workspace,
    outline: outline::Outline,
    plugins: plugins::Plugins,
    previews: preview::Previews,
    project: project::Project,
    /// `next-error` がたどる一覧。
    results: Option<BufferId>,
    runs: once::Runs,
    shell: Option<interactive::Shell>,
    suggestion: Option<completion::Suggestion>,
    /// ファイルが開くのを待っている、結果の置き換え。
    sweep: Option<Box<Sweep>>,
    translator: translation::Translator,
    waits: answer::Waits,
    wanted_dir: files::folder::Wanted,
    yank: Option<kill::Yank>,
}

impl Features {
    /// エディタを終えると、途中で止まる仕事をしているものの名前。
    pub(in crate::commands) fn unfinished(&self) -> Vec<&str> {
        self.agent.iter().filter(|agent| agent.is_working()).map(|agent| agent.name()).collect()
    }

    /// ディスクの上で、何かが動いたかもしれない。ツリーを読み直す。
    pub fn tree_moved(&mut self) {
        self.tree.listed.doubt();
    }

    /// ファイルかフォルダの名前が変わった。
    pub fn files_moved(&mut self, from: &Path, to: &Path, env: &Environment) {
        self.agent.iter_mut().for_each(|agent| agent.files_moved(from, to, env));
    }

    /// 今のフォルダを決めた。前に見ていたプロジェクトより、そちらを見せる。
    pub(in crate::commands) fn leave_project(&mut self) {
        self.tree.project = None;
    }

    /// 控えてある画面を、編集に追い付かせる。
    pub fn follow_edits(&mut self, buffers: &Buffers) {
        self.diff.before().into_iter().for_each(|before| before.catch_up(buffers));
    }

    /// 消えたバッファについて覚えていたことを捨てる。
    pub fn forget(&mut self, id: BufferId) {
        self.previews.forget(id);
        self.panels.forget(id);
        self.release(id);
    }

    /// 一覧やシェルでなくなったバッファから、手を離す。
    pub fn release(&mut self, id: BufferId) {
        self.diff.forget(id);
        self.previews.release(id);
        self.plugins.forget(id);
        self.results.take_if(|r| *r == id);
        self.grep.forget(id);
        self.shell.take_if(|shell| shell.is_of(id));
    }
}

/// キーの層のすべて。標準の割り当てと名前が合うかを確かめるのに使う。
pub const LAYERS: &[Layer] = &[
    Layer::GLOBAL,
    Layer::MINIBUFFER,
    Layer::SEARCH,
    Layer::REPLACE,
    Layer::JUMP,
    about::LAYER,
    agent::COMPOSER_LAYER,
    agent::TALK_LAYER,
    apropos::LAYER,
    calc::LAYER,
    diff::LAYER,
    diff::EDIT_LAYER,
    diff::FOLDERS_LAYER,
    git_actions::DIFF_LAYER,
    git_actions::MESSAGE_LAYER,
    git_panel::LAYER,
    settings_panel::LAYER,
    bookmark::LAYER,
    buffer_menu::LAYER,
    completion::LAYER,
    tree::LAYER,
    grep::LAYER,
    indent::LAYER,
    interactive::LAYER,
    occur::LAYER,
    answer::LAYER,
    panel::LAYER,
    preview::LAYER,
    Layer::SWEEP,
    self::japanese::lexicon::LAYER,
];

/// 名前からコマンドを引く表。プラグインのコマンドも同じ表に入る。
#[derive(Debug)]
pub struct Catalog {
    commands: BTreeMap<&'static str, &'static CommandSpec>,
    /// 足したコマンドの説明。読み直すと変わる。
    docs: BTreeMap<&'static str, String>,
    /// これまでに足したことのあるコマンド。読み直すたびに作っては溜まるので、同じ名前なら前のものを使う。
    made: BTreeMap<&'static str, &'static CommandSpec>,
}

impl Default for Catalog {
    fn default() -> Self {
        let mut commands: BTreeMap<_, _> = settings::COMMANDS.iter().map(|c| (c.name, c)).collect();
        commands.extend(BUILT_IN.iter().copied().flatten().copied().flatten().map(|c| (c.name, c)));
        Self { commands, docs: BTreeMap::new(), made: BTreeMap::new() }
    }
}

impl Catalog {
    pub fn get(&self, name: &str) -> Option<&'static CommandSpec> {
        self.commands.get(name).copied()
    }

    /// 使う人に見せる説明。
    pub fn doc(&self, spec: &CommandSpec) -> &str {
        self.docs.get(spec.name).map_or(spec.doc, String::as_str)
    }

    /// コマンドを足す。もうある名前は置き換えられない。
    pub(crate) fn add(
        &mut self,
        name: &str,
        doc: String,
        make: impl FnOnce(&'static str) -> CommandSpec,
    ) -> Result<&'static str, String> {
        if self.docs.contains_key(name) {
            return Err("another plugin already has this command".into());
        }
        if self.commands.contains_key(name) {
            return Err("already a built-in command".into());
        }
        let spec = match self.made.get(name) {
            Some(spec) => *spec,
            None => &*Box::leak(Box::new(make(String::leak(name.to_owned())))),
        };
        self.made.insert(spec.name, spec);
        self.docs.insert(spec.name, doc);
        self.commands.insert(spec.name, spec);
        Ok(spec.name)
    }

    /// 足したコマンドをすべて外す。
    pub(crate) fn remove_added(&mut self) {
        for name in std::mem::take(&mut self.docs).into_keys() {
            self.commands.remove(name);
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &'static CommandSpec> {
        self.commands.values().copied()
    }

    /// `M-x` の候補に出す名前。
    pub(crate) fn names(&self) -> impl Iterator<Item = &'static str> + Clone {
        self.commands.values().filter(|c| !c.traits.contains(Traits::INTERNAL)).map(|c| c.name)
    }
}

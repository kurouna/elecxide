//! 開く・保存・終了の進行。実際の読み書きは `Effect` で頼み、返事を `HostEvent` で受け取る。

mod open;
mod save;

use std::collections::VecDeque;
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::editor::Editor;
use crate::event::{Effect, HostEvent, Renamed, Request};
use crate::model::buffer::{Buffer, BufferId, SavePoint};
use crate::model::marks::Marker;
use crate::model::marks::highlight::Highlights;
use crate::outside::host::Host;
use crate::outside::paths;

/// 見せるペイン。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pane {
    Here,
    Other,
    /// ここに見せるだけで、選んでいるサイドバーに残る。
    Peek,
    /// 一覧から見せる。もう見せているペインか、一覧ではないペイン。`stay` なら一覧に残る。
    Beside {
        stay: bool,
    },
}

/// バッファの中の行き先。
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Spot {
    At(Marker),
    /// 行と、行の中のバイト。どちらも 0 から。
    Line(usize, Range<usize>),
}

/// 読んだ内容の使い道。
#[derive(Clone, Debug)]
pub(crate) enum OpenUse {
    Visit {
        read_only: bool,
        pane: Pane,
        spot: Option<Spot>,
    },
    /// 頼んだバッファの、頼んだときのカーソルの位置に入れる。
    Insert(BufferId, Marker),
    Revert(BufferId),
    /// grep の結果を置き換える。
    Sweep,
}

#[derive(Clone, Debug)]
pub(crate) struct OpenPlan {
    pub path: PathBuf,
    pub usage: OpenUse,
}

impl OpenPlan {
    /// 選んでいるペインで、ふつうに開く。
    pub fn here(path: PathBuf) -> Self {
        Self { path, usage: OpenUse::Visit { read_only: false, pane: Pane::Here, spot: None } }
    }
}

#[derive(Debug)]
pub(crate) struct Opening {
    request: Request,
    plan: OpenPlan,
}

/// 名前を変えている途中のもの。
#[derive(Debug)]
struct Renaming {
    request: Request,
    from: PathBuf,
    is_in_tree: bool,
}

#[derive(Debug)]
pub(crate) struct Saving {
    request: Request,
    buffer: BufferId,
    path: PathBuf,
    /// 書き始めたときの版。書いている間の編集は、未保存のまま残る。
    point: SavePoint,
    /// 頼んだときの、入力の数。
    typed: u64,
    how: Saves,
    /// 書いている間にもう一度保存した。書き終わったら続けて書く。
    again: bool,
}

/// 保存のしかた。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Saves {
    /// 使う人が頼んだ。ディスク側が変わっていれば、上書きしてよいか尋ねる。
    Asked,
    /// 上書きしてよいと答えた。
    Overwriting,
    /// 使う人の知らないうちに書く。困ったことがあれば、知らせるだけにする。
    Unasked,
}

/// 終了を待っている間。
#[derive(Debug)]
struct Quitting {
    /// 捨ててよいと答えた変更。答えた後に打った分は含まない。
    discarded: Vec<(BufferId, u64)>,
}

/// 進行中の読み書き。
#[derive(Debug, Default)]
pub(crate) struct Files {
    opening: Option<Opening>,
    saving: Vec<Saving>,
    /// 名前を変えている途中のファイルかフォルダ。
    renaming: Vec<Renaming>,
    /// ディスク側が変わっていて書けなかった保存。手が空いたら、上書きしてよいか順に尋ねる。
    conflicts: VecDeque<(BufferId, PathBuf)>,
    /// 入力の数がこのままなら、もう尋ねてよい。
    quiet_at: Option<u64>,
    /// 打つのが止まるのを待っている。そのときの入力の数と。
    pause: Option<(u64, Request)>,
    /// 書き終わるのを待って終了する。
    quitting: Option<Quitting>,
    /// 書けなかった保存の数。書き終わるのを待つものは、始めたときの数と比べて、書けたかを知る。
    pub(crate) failures: u64,
}

impl Files {
    /// 書き終わっていない保存がある。
    pub(crate) fn is_saving(&self) -> bool {
        !self.saving.is_empty()
    }

    pub fn is_opening(&self) -> bool {
        self.opening.is_some()
    }

    pub fn conflict(&self) -> Option<&Path> {
        self.conflicts.front().map(|(_, path)| path.as_path())
    }

    /// 無くなるバッファについて尋ねるのをやめる。書いている途中のものは、書き終える。
    pub fn forget(&mut self, id: BufferId) {
        self.conflicts.retain(|(owner, _)| *owner != id);
    }

    /// 頼まれた保存ができなかった。それを待っていたことは、もうしない。
    fn save_failed(&mut self) {
        self.failures += 1;
        self.cancel_quit();
    }

    pub fn cancel_quit(&mut self) {
        self.quitting = None;
    }
}

impl Editor {
    pub(crate) fn host_event(&mut self, event: HostEvent, host: &mut dyn Host) {
        match event {
            HostEvent::Opened(request, result) => {
                if let Some(opening) = self.files.opening.take_if(|o| o.request == request) {
                    self.display.reveal = true;
                    self.opened(opening.plan, result);
                }
            }
            HostEvent::Saved(request, result) => {
                if let Some(at) = self.files.saving.iter().position(|s| s.request == request) {
                    let saving = self.files.saving.remove(at);
                    self.saved(saving, result);
                }
            }
            HostEvent::Renamed(request, result) => {
                if let Some(at) = self.files.renaming.iter().position(|r| r.request == request) {
                    let renaming = self.files.renaming.remove(at);
                    self.renamed(&renaming, result);
                }
            }
            HostEvent::Highlighted { buffer, seq, language, spans } => {
                if let Some(buffer) = self.buffers.get_mut(buffer).filter(|b| b.language.name == language) {
                    buffer.highlights = Highlights::new(seq, spans);
                }
            }
            HostEvent::Outlined { buffer, seq, symbols } => {
                // 古い版のものなら、新しいものがこの後に届く
                if self.buffers.get(buffer).is_some_and(|b| b.log().seq() == seq) {
                    self.outline_found(buffer, symbols);
                }
            }
            HostEvent::Edits(edits) => {
                let request = edits.request;
                let result = self.apply_edits(edits);
                self.effects.push(Effect::Edited(request, result));
            }
            HostEvent::Reply { request, reply, done } => self.answered(request, reply, done, host),
            HostEvent::Message(message) => self.echo(message),
            HostEvent::Fonts(fonts) => self.env.fonts = fonts,
            HostEvent::InputMethod(label) => self.notes.input_method = label,
            HostEvent::Activated(is_active) => {
                if is_active {
                    self.touched();
                } else {
                    // ほかのウィンドウに移られると、ボタンを離したことが届かない
                    self.keyboard.grab = None;
                    self.note_session();
                }
            }
            HostEvent::Touched => self.touched(),
            HostEvent::CloseRequested => {
                self.close_minibuffer();
                self.finish_mode();
                self.keyboard.cancel();
                self.run_named("quit", Vec::new(), host);
            }
        }
    }

    /// 外で何かが変わったかもしれない。
    pub(crate) fn touched(&mut self) {
        self.doubt_changes();
        self.projects.doubt();
        self.features.tree.listed.doubt();
        self.check_files();
    }

    /// ファイルかフォルダの名前を変え、そこにあるファイルのバッファも付いて行かせる。
    ///
    /// `is_in_tree` なら、済んだ後に、ツリーで新しい名前のものを選ぶ。
    pub(crate) fn rename(&mut self, from: PathBuf, to: PathBuf, is_in_tree: bool) -> Result<(), String> {
        if let Some(taken) = self.taken_by_moving(&from, &to) {
            return Err(format!("Another buffer is visiting {}", taken.display()));
        }
        let request = self.request();
        self.effects.push(Effect::Rename { request, from: from.clone(), to });
        self.files.renaming.push(Renaming { request, from, is_in_tree });
        Ok(())
    }

    /// `from` を `to` に変えると、別のバッファが開いているファイルと同じになる名前。
    ///
    /// 同じファイルのバッファが 2 つになると、後で保存した方が、もう片方を消す。
    fn taken_by_moving(&self, from: &Path, to: &Path) -> Option<PathBuf> {
        let inside = |path: &Path| paths::below(path, from, &self.env);
        let open = || self.buffers.iter().filter_map(|(_, b)| b.path.as_deref());
        // `to` があるフォルダなら、その中へ移る。ディスクにあるファイルを、その中で開いていれば確か。なければ、どちらも確かめる
        let is_folder = self.buffers.iter().any(|(_, b)| {
            let path = b.path.as_deref().filter(|path| b.stamp.is_some() && inside(path).is_none());
            path.and_then(|path| paths::below(path, to, &self.env)).is_some_and(|rest| rest != Path::new(""))
        });
        let ends = [(!is_folder).then(|| to.to_owned()), from.file_name().map(|name| to.join(name))];
        let rests: Vec<_> = std::iter::once(PathBuf::new()).chain(open().filter_map(inside)).collect();
        let new = ends.into_iter().flatten().flat_map(|end| {
            // 空のものをつなぐと、終わりに区切りが付く
            let join = move |rest: &PathBuf| {
                if rest.as_os_str().is_empty() { end.clone() } else { end.join(rest) }
            };
            rests.iter().map(join)
        });
        let is_taken = |new: &PathBuf| {
            open().any(|other| inside(other).is_none() && paths::same_file(other, new, &self.env))
        };
        new.into_iter().find(is_taken)
    }

    fn renamed(&mut self, Renaming { from, is_in_tree, .. }: &Renaming, result: Result<Renamed, String>) {
        match result {
            Ok(Renamed { path, moved }) => {
                let done = if moved { "Renamed to" } else { "Now visiting" };
                self.echo(format!("{done} {}", path.display()));
                let inside = |(id, b): (BufferId, &Buffer)| {
                    let rest = paths::below(b.path.as_deref()?, from, &self.env)?;
                    Some((id, if rest.as_os_str().is_empty() { path.clone() } else { path.join(rest) }))
                };
                for (id, path) in self.buffers.iter().filter_map(inside).collect::<Vec<_>>() {
                    self.set_path(id, path);
                }
                self.features.tree.listed.doubt();
                if *is_in_tree {
                    self.select_in_tree(path);
                }
            }
            Err(reason) => self.fail(reason),
        }
    }

    /// 別のファイルのバッファにする。
    fn set_path(&mut self, id: BufferId, path: PathBuf) {
        // 前のファイルを読んでも、もう使えない
        self.stop_loading(id);
        // 一覧やシェルを書き出すと、ただのファイルになる。動いているものは、もう書き足せない
        if self.buffers.get(id).is_some_and(|b| b.layer.is_some()) {
            self.cancel_jobs_of(id);
            self.features.release(id);
        }
        let name = self.buffers.unique_name(&paths::name_of(&path), Some(id));
        if let Some(buffer) = self.buffers.get_mut(id) {
            for (_, asked) in self.files.conflicts.iter_mut().filter(|(owner, _)| *owner == id) {
                if buffer.path.as_ref() == Some(asked) {
                    asked.clone_from(&path);
                }
            }
            buffer.set_path(path);
            buffer.name = name;
        }
    }
}

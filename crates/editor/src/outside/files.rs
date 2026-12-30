//! 開く・保存・終了の進行。実際の読み書きは `Effect` で頼み、返事を `HostEvent` で受け取る。

use std::collections::VecDeque;
use std::ops::Range;
use std::path::{Path, PathBuf};

use constants::files::QUESTION_PAUSE;
use text::LineEnding;

use crate::editor::Editor;
use crate::event::{
    Effect, HostEvent, LoadedFile, OpenError, Renamed, Request, SaveError, SaveGuard, SaveRequest, SavedFile,
};
use crate::input::dispatch::Step;
use crate::model::buffer::{Buffer, BufferId, Outside, SavePoint};
use crate::model::highlight::Highlights;
use crate::model::marker::Marker;
use crate::model::undo::EditKind;
use crate::outside::host::Host;
use crate::outside::paths;
use crate::window::layout::{Axis, WindowId};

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
    /// カーソルの位置に入れる。
    Insert,
    Revert(BufferId),
}

#[derive(Clone, Debug)]
pub(crate) struct OpenPlan {
    pub path: PathBuf,
    pub usage: OpenUse,
}

#[derive(Debug)]
pub(crate) struct Opening {
    request: Request,
    plan: OpenPlan,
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
    renaming: Vec<(Request, PathBuf)>,
    /// ディスク側が変わっていて書けなかった保存。手が空いたら、上書きしてよいか順に尋ねる。
    conflicts: VecDeque<(BufferId, PathBuf)>,
    /// 入力の数がこのままなら、もう尋ねてよい。
    quiet_at: Option<u64>,
    /// 打つのが止まるのを待っている。そのときの入力の数と。
    pause: Option<(u64, Request)>,
    /// 書き終わるのを待って終了する。
    quitting: Option<Quitting>,
}

impl Files {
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

    pub fn cancel_quit(&mut self) {
        self.quitting = None;
    }
}

impl Editor {
    /// ファイルを開く。もう開いていれば、そのバッファを表示する。
    pub fn open(&mut self, path: impl Into<PathBuf>) {
        let usage = OpenUse::Visit { read_only: false, pane: Pane::Here, spot: None };
        self.start_opening(OpenPlan { path: path.into(), usage });
    }

    /// 相対パスの基準。今のファイルのフォルダ、無ければ起動したフォルダ。
    pub(crate) fn base_dir(&self) -> PathBuf {
        self.buffer().dir().unwrap_or(&self.env.current_dir).to_owned()
    }

    pub(crate) fn buffer_visiting(&self, path: &Path) -> Option<BufferId> {
        self.buffers.find(|b| b.path.as_deref().is_some_and(|p| paths::same_file(p, path, &self.env)))
    }

    pub(crate) fn start_opening(&mut self, plan: OpenPlan) {
        let plan = OpenPlan { path: paths::clean(&plan.path), ..plan };
        if self.files.opening.is_some() {
            return self.keyboard.steps.push_back(Step::Open(plan));
        }
        if let &OpenUse::Visit { read_only, pane, ref spot } = &plan.usage
            && let Some(id) = self.buffer_visiting(&plan.path).filter(|id| !self.buffers[*id].is_unread)
        {
            if read_only && let Some(buffer) = self.buffers.get_mut(id) {
                buffer.read_only = true;
            }
            return self.visit(id, pane, spot.as_ref());
        }
        let request = self.request();
        self.echo(format!("Opening {}…", plan.path.display()));
        self.effects.push(Effect::Open { request, path: plan.path.clone() });
        self.files.opening = Some(Opening { request, plan });
    }

    /// ファイルを開いている途中か。
    pub fn is_opening(&self) -> bool {
        self.files.is_opening() || self.is_reading()
    }

    /// 開くのをやめる。
    pub fn cancel_opening(&mut self) {
        self.files.opening = None;
        self.stop_reading();
        self.keyboard.steps.clear();
        self.keyboard.cancel();
        self.echo("Quit");
    }

    pub(crate) fn visit(&mut self, id: BufferId, pane: Pane, spot: Option<&Spot>) {
        let (before, from) = (self.windows.configuration(), self.windows.focus());
        if pane == Pane::Peek {
            self.keep_origin();
        }
        self.windows.focus_target();
        match pane {
            Pane::Here | Pane::Peek => {}
            Pane::Other => self.select_other_window(Axis::Row),
            Pane::Beside { .. } => self.select_window_for(id),
        }
        self.show_buffer(id);
        if pane != Pane::Peek {
            self.note_recent(id);
        }
        if let Some(spot) = spot {
            self.land(id, spot);
        }
        if matches!(pane, Pane::Beside { stay: true } | Pane::Peek) {
            self.windows.select(from);
        }
        self.windows.record(before);
    }

    /// 今のペインを行き先へ動かし、次の打鍵まで目立たせる。
    fn land(&mut self, id: BufferId, spot: &Spot) {
        let mut doc = self.pane();
        let text = doc.text();
        let line = match spot {
            Spot::At(at) => text.line_range(text.line_of(at.at())),
            Spot::Line(line, _) => text.line_range((*line).min(text.line_count() - 1)),
        };
        let (at, found) = match spot {
            Spot::At(at) => (at.at(), line),
            Spot::Line(_, columns) => {
                let place = |column: usize| text.floor((line.start + column).min(line.end));
                let found = place(columns.start)..place(columns.end);
                (found.start, if found.is_empty() { line } else { found })
            }
        };
        doc.push_mark();
        doc.set_cursor(at);
        let locus = doc.buffer.span(found);
        self.display.locus = Some((id, locus));
        self.display.reveals.push(self.windows.target());
    }

    /// そのバッファを見せるペインを選ぶ。もう見せているペイン、別のペイン、無ければ下に分けたペイン。
    pub(crate) fn select_window_for(&mut self, id: BufferId) {
        if self.view().buffer == id {
            return;
        }
        let shows = |w: &WindowId| self.windows.view(*w).is_some_and(|v| v.buffer == id);
        match self.windows.ids().into_iter().find(shows) {
            Some(window) => {
                self.remember_point();
                self.windows.select(window);
            }
            None => self.select_other_window(Axis::Column),
        }
    }

    /// 別のペインを選ぶ。1 つしか無ければ分ける。
    pub(crate) fn select_other_window(&mut self, axis: Axis) {
        self.remember_point();
        let next = match self.windows.neighbor(1) {
            only if only == self.windows.target() => self.windows.split(axis),
            next => next,
        };
        self.windows.select(next);
    }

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
                if let Some(at) = self.files.renaming.iter().position(|(r, _)| *r == request) {
                    let (_, from) = self.files.renaming.remove(at);
                    self.renamed(&from, result);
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
                    self.note_session();
                }
            }
            HostEvent::Touched => self.touched(),
            HostEvent::CloseRequested => {
                self.close_minibuffer();
                self.finish_mode();
                self.keyboard.cancel();
                if let Some(quit) = self.catalog.get("quit") {
                    self.run(quit, None, Vec::new(), host);
                }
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

    // --- 開く ---

    fn opened(&mut self, plan: OpenPlan, result: Result<LoadedFile, OpenError>) {
        self.notes.echo = None;
        let shown = plan.path.display().to_string();
        let loaded = match (result, &plan.usage) {
            (Ok(loaded), _) => Some(loaded),
            (Err(OpenError::NotFound), OpenUse::Visit { .. }) => None,
            (Err(OpenError::NotFound), _) => return self.fail(format!("File not found: {shown}")),
            (Err(OpenError::IsDirectory), OpenUse::Visit { .. }) => return self.visit_dir(plan.path),
            (Err(OpenError::IsDirectory), _) => return self.fail(format!("{shown} is a directory")),
            (Err(OpenError::Other(reason)), _) => return self.fail(format!("Cannot open {shown}: {reason}")),
        };
        match (plan.usage, loaded) {
            (OpenUse::Visit { read_only, pane, spot }, loaded) => {
                let id = self.add_file(&plan.path, loaded, read_only);
                self.visit(id, pane, spot.as_ref());
            }
            (OpenUse::Insert, Some(loaded)) => {
                let mut doc = self.doc();
                let at = doc.cursor();
                doc.push_mark();
                doc.replace_to(at..at, &loaded.content, EditKind::Paste, at);
            }
            (OpenUse::Revert(id), Some(loaded)) => self.reverted(id, loaded),
            (_, None) => {}
        }
    }

    /// 読んだファイルのバッファ。名前だけのバッファがあれば、それに入れる。
    fn add_file(&mut self, path: &Path, loaded: Option<LoadedFile>, read_only: bool) -> BufferId {
        let id = self.buffer_visiting(path).unwrap_or_else(|| self.add_unread(path));
        if self.buffers[id].is_unread {
            self.read_into(id, loaded, read_only);
        }
        id
    }

    /// 名前だけのバッファに、読んだ内容を入れる。`None` なら、まだ無いファイル。
    pub(crate) fn read_into(&mut self, id: BufferId, loaded: Option<LoadedFile>, read_only: bool) {
        let place = self.buffers.get(id).and_then(|b| self.place_in(b.path.as_deref()?));
        let Some(buffer) = self.buffers.get_mut(id) else { return };
        (buffer.is_unread, buffer.read_only) = (false, read_only);
        let mut message = None;
        if let Some(loaded) = loaded {
            let is_mixed = LineEnding::is_mixed(&loaded.content);
            buffer.reset(loaded.content, loaded.encoding);
            buffer.stamp = Some(loaded.stamp);
            buffer.is_locked = loaded.read_only || loaded.lossy;
            buffer.read_only |= buffer.is_locked;
            if loaded.lossy {
                message = Some(format!("Some bytes are not valid {}; opened read-only", buffer.encoding));
            } else if is_mixed {
                message = Some(mixed(buffer.line_ending));
            }
        } else {
            message = Some("(New file)".into());
        }
        if let Some((line, column)) = place.filter(|(line, _)| *line < buffer.text().line_count()) {
            let line = buffer.text().line_range(line);
            buffer.last_point = buffer.text().floor((line.start + column).min(line.end));
        }
        // 読む前から見えていたペインも、覚えていた位置から始める
        self.display.reveals.extend(self.windows.restart(id, buffer));
        message.into_iter().for_each(|m| self.echo(m));
    }

    fn reverted(&mut self, id: BufferId, loaded: LoadedFile) {
        let is_mixed = LineEnding::is_mixed(&loaded.content);
        self.replace_with(id, loaded);
        let Some(buffer) = self.buffers.get(id) else { return };
        let ending = buffer.line_ending;
        self.echo(if is_mixed { mixed(ending) } else { "Reverted buffer".into() });
    }

    /// 読んだ内容にする。
    pub(crate) fn replace_with(&mut self, id: BufferId, loaded: LoadedFile) {
        let Some(buffer) = self.buffers.get_mut(id) else { return };
        self.windows.reload(id, buffer, loaded.content, loaded.encoding);
        (buffer.stamp, buffer.outside) = (Some(loaded.stamp), Outside::Same);
        // ファイルの都合が変わらなければ、使う人が決めたままにする
        let is_locked = loaded.read_only || loaded.lossy;
        if std::mem::replace(&mut buffer.is_locked, is_locked) != is_locked {
            buffer.read_only = is_locked;
        }
    }

    pub(crate) fn is_saving(&self, id: BufferId) -> bool {
        self.files.saving.iter().any(|s| s.buffer == id)
    }

    // --- 終了 ---

    /// 書き終わったら終える。`discards` なら、今ある変更は捨ててよい。
    pub(crate) fn quit(&mut self, discards: bool) {
        let discarded = if discards { self.modified() } else { Vec::new() };
        let discarded = discarded.into_iter().map(|id| (id, self.buffers[id].log().seq())).collect();
        self.files.quitting = Some(Quitting { discarded });
    }

    /// 書き終わっていれば終える。待つ間に打った分が残っていれば、終えずに知らせる。
    pub(crate) fn quit_when_ready(&mut self) {
        if !self.files.saving.is_empty() || !self.files.renaming.is_empty() {
            return;
        }
        if self.is_writing_git() {
            // 途中で止めると、保管庫が中途半端に残る
            if self.files.quitting.is_some() {
                self.echo("Waiting for Git to finish… (M-x git-stop to stop it)");
            }
            return;
        }
        let Some(Quitting { discarded }) = self.files.quitting.take() else { return };
        let is_kept = |id: &BufferId| !discarded.contains(&(*id, self.buffers[*id].log().seq()));
        let left: Vec<_> = self.modified().into_iter().filter(is_kept).collect();
        if !left.is_empty() {
            return self.echo(format!("Not exiting: {} has unsaved changes", self.names(&left)));
        }
        let all: Vec<_> = self.buffers.ids().collect();
        self.note_places(&all);
        self.note_session();
        self.effects.push(Effect::Quit);
    }

    // --- 保存 ---

    /// 保存を始める。`path` を変えると、書けた後にそのファイルのバッファになる。
    pub(crate) fn save(&mut self, id: BufferId, path: PathBuf, how: Saves) -> Result<(), String> {
        let old = self.buffers.get(id).and_then(|b| b.path.as_deref());
        let is_in =
            |(_, from): &(_, PathBuf)| old.is_some_and(|p| paths::below(p, from, &self.env).is_some());
        if self.files.renaming.iter().any(is_in) {
            // 前の名前で書くと、変えたばかりのファイルが 2 つになる
            return Err("Not saved: the file is being renamed".into());
        }
        if self.buffers.get(id).is_some_and(|b| b.is_unread) {
            return Err("Not saved: the file is not read yet".into());
        }
        // 書く前の中身を読んでも、もう使えない
        self.stop_loading(id);
        let request = self.request();
        let Some(buffer) = self.buffers.get_mut(id) else { return Ok(()) };
        if let Some(saving) = self.files.saving.iter_mut().find(|s| s.buffer == id && s.path == path) {
            if how != Saves::Unasked {
                (saving.again, saving.how) = (true, how);
            }
            return Ok(());
        }
        let guard = match buffer.stamp {
            _ if how == Saves::Overwriting => SaveGuard::Overwrite,
            Some(stamp) if buffer.path.as_ref() == Some(&path) => SaveGuard::Unchanged(stamp),
            _ => SaveGuard::Absent,
        };
        let point = buffer.save_point();
        let save = SaveRequest {
            path: path.clone(),
            text: buffer.text().clone(),
            encoding: buffer.encoding.clone(),
            line_ending: buffer.line_ending,
            guard,
        };
        self.effects.push(Effect::Save(request, save));
        self.files.saving.push(Saving {
            request,
            buffer: id,
            path,
            point,
            typed: self.keyboard.typed,
            how,
            again: false,
        });
        Ok(())
    }

    fn saved(&mut self, saving: Saving, result: Result<SavedFile, SaveError>) {
        let Saving { buffer: id, path, point, typed, how, again, .. } = saving;
        let shown = path.display().to_string();
        let reason = match result {
            Ok(file) => {
                if self.buffers.get(id).is_some_and(|b| b.path.as_ref() != Some(&path)) {
                    self.set_path(id, path.clone());
                }
                if let Some(buffer) = self.buffers.get_mut(id) {
                    buffer.stamp = Some(file.stamp);
                    buffer.outside = Outside::Same;
                    buffer.mark_saved(point);
                }
                if how == Saves::Unasked {
                    return self.echo(format!("Auto-saved {shown}"));
                }
                self.note_recent(id);
                let next = if again { self.save(id, path, Saves::Asked) } else { Ok(()) };
                return self.echo(next.err().unwrap_or_else(|| format!("Wrote {shown}")));
            }
            Err(SaveError::Conflict) if how == Saves::Unasked => {
                return self.mark_outside(id, Outside::Changed);
            }
            // もう無いバッファのことは尋ねない
            Err(SaveError::Conflict) if self.buffers.get(id).is_none() => "it changed on disk".into(),
            Err(SaveError::Conflict) => {
                self.files.cancel_quit();
                self.files.quiet_at = Some(typed);
                return self.files.conflicts.push_back((id, path));
            }
            Err(SaveError::Unencodable(chars)) => {
                let encoding = self.buffers.get(id).map_or("", |b| b.encoding.as_str());
                let chars: String = chars.into_iter().collect();
                format!("{encoding} cannot encode {chars} (M-x set-encoding)")
            }
            Err(SaveError::Other(reason)) => reason,
        };
        self.files.cancel_quit();
        self.echo(format!("Not saved: {shown}: {reason}"));
    }

    fn set_path(&mut self, id: BufferId, path: PathBuf) {
        // 前のファイルを読んでも、もう使えない
        self.stop_loading(id);
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let name = self.buffers.unique_name(&name, Some(id));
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

    // --- 名前を変える ---

    /// ファイルかフォルダの名前を変え、そこにあるファイルのバッファも付いて行かせる。
    pub(crate) fn rename(&mut self, from: PathBuf, to: PathBuf) {
        let request = self.request();
        self.effects.push(Effect::Rename { request, from: from.clone(), to });
        self.files.renaming.push((request, from));
    }

    fn renamed(&mut self, from: &Path, result: Result<Renamed, String>) {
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
            }
            Err(reason) => self.fail(reason),
        }
    }

    /// 今のバッファを保存する先。別の名前で保存している途中なら、その新しい名前。
    pub(crate) fn destination(&self, id: BufferId) -> Option<PathBuf> {
        let saving = self.files.saving.iter().rev().find(|s| s.buffer == id).map(|s| s.path.clone());
        saving.or_else(|| self.buffers.get(id)?.path.clone())
    }

    /// 上書きしてよいか尋ねる。打っている間は、打ちかけの文字が答えにならないよう、止まるまで待つ。
    pub(crate) fn ask_about_conflicts(&mut self, host: &mut dyn Host) {
        let k = &self.keyboard;
        let (typed, is_free) = (k.typed, self.mode.is_edit() && k.pending.is_empty() && k.steps.is_empty());
        if !is_free || self.files.conflicts.is_empty() {
            return;
        }
        if self.files.quiet_at == Some(typed) {
            if let Some(command) = self.catalog.get("overwrite-changed-file") {
                self.run(command, None, Vec::new(), host);
            }
        } else if self.files.pause.is_none_or(|(at, _)| at != typed) {
            if let Some((_, old)) = self.files.pause {
                self.cancel(old);
            }
            let request = self.wait(QUESTION_PAUSE, |e, _, _| {
                e.files.quiet_at = e.files.pause.take().map(|(at, _)| at);
            });
            self.files.pause = Some((typed, request));
        }
    }

    /// 尋ね終えたものを取り出す。続きがあれば、すぐに尋ねてよい。
    pub(crate) fn take_conflict(&mut self) -> Option<(BufferId, PathBuf)> {
        self.files.quiet_at = Some(self.keyboard.typed);
        self.files.conflicts.pop_front()
    }

    /// 未保存のバッファ。
    pub(crate) fn modified(&self) -> Vec<BufferId> {
        self.buffers.iter().filter(|(_, b)| b.is_modified()).map(|(id, _)| id).collect()
    }

    /// 書き換えたバッファの名前を、尋ねる文に入れる形で返す。
    pub(crate) fn modified_names(&self) -> String {
        self.names(&self.modified())
    }

    fn names(&self, ids: &[BufferId]) -> String {
        ids.iter().map(|id| self.buffers[*id].name.as_str()).collect::<Vec<_>>().join(", ")
    }

    /// 未保存のバッファをすべて保存する。ファイルの無いバッファがあれば、どれも保存しない。
    pub(crate) fn save_modified(&mut self) -> Result<usize, String> {
        let modified = self.modified();
        if let Some(b) = modified.iter().map(|id| &self.buffers[*id]).find(|b| b.path.is_none()) {
            return Err(format!("{} has no file; save it with C-x C-w first", b.name));
        }
        for id in &modified {
            if let Some(path) = self.buffers[*id].path.clone() {
                self.save(*id, path, Saves::Asked)?;
            }
        }
        Ok(modified.len())
    }
}

fn mixed(ending: LineEnding) -> String {
    format!("Mixed line endings; saving will use {} everywhere", ending.label())
}

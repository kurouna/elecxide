//! ファイルを開く、読み直す、ほかのファイルを差し込む。

use std::path::{Path, PathBuf};

use text::{LineCol, LineEnding};

use super::{OpenPlan, OpenUse, Opening, Pane};
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{Effect, LoadedFile, OpenError, Reply, Task};
use crate::input::dispatch::Step;
use crate::model::buffer::{BufferId, Outside};
use crate::model::listing::Spot;
use crate::model::marks::found::locate;
use crate::model::refusal::GONE;
use crate::model::refusal::READ_ONLY;
use crate::model::revision::Revision;
use crate::model::undo::EditKind;
use crate::outside::jobs::Answer;
use crate::window::layout::{Axis, WindowId};

impl Editor {
    /// ファイルを開く。もう開いていれば、そのバッファを表示する。続けて頼めば、頼んだ順に開く。
    pub fn open(&mut self, path: impl Into<PathBuf>) {
        let plan = OpenPlan::here(path.into());
        if self.keyboard.steps.is_empty() {
            self.start_opening(plan);
        } else {
            self.keyboard.steps.push_back(Step::Open(plan));
        }
    }

    /// 相対パスの基準。今のファイルのフォルダ、無ければ `current_dir`。
    pub(crate) fn base_dir(&self) -> PathBuf {
        self.buffer().dir().unwrap_or_else(|| self.current_dir()).to_owned()
    }

    /// ファイルの無いバッファで基準になるフォルダ。使う人が決めていなければ、起動したフォルダ。
    pub(crate) fn current_dir(&self) -> &Path {
        let chosen = self.settings().current_dir.as_deref();
        // `config.json` に書いたものが読めない形なら、使わない。ネットワークの上は、触るだけで名乗ることになる
        chosen.filter(|dir| dir.is_absolute() && !paths::is_network(dir)).unwrap_or(&self.env.current_dir)
    }

    pub(crate) fn buffer_visiting(&self, path: &Path) -> Option<BufferId> {
        self.buffers.find(|b| b.path.as_deref().is_some_and(|p| paths::same_file(p, path, &self.env)))
    }

    pub(crate) fn start_opening(&mut self, plan: OpenPlan) {
        let plan = OpenPlan { path: paths::clean(&plan.path), ..plan };
        if self.files.opening.is_some() {
            return self.keyboard.steps.push_back(Step::Open(plan));
        }
        if self.opens_as_workspace(&plan) {
            let path = plan.path.to_string_lossy().into_owned();
            // 今のものを書いてあるかを、尋ねることがある
            return self.keyboard.steps.push_front(Step::Run("open-workspace", vec![path]));
        }
        if let &OpenUse::Visit { read_only, pane, ref spot } = &plan.usage
            && let Some(id) = self.buffer_visiting(&plan.path).filter(|id| !self.buffers[*id].is_unread)
        {
            if read_only && let Some(buffer) = self.buffers.get_mut(id) {
                buffer.read_only = true;
            }
            return self.visit(id, pane, spot.as_ref());
        }
        let path = plan.path.clone();
        let request = if let OpenUse::Revert(id) = plan.usage {
            let Some(buffer) = self.buffers.get(id) else { return };
            // 持ち主を付けない。待つ間にバッファが消えても、返事が来て待ち終わる
            self.start(Task::Reload { path, basis: buffer.basis() }, None, |e, answer, _| {
                e.read_again(answer)
            })
        } else {
            let request = self.request();
            self.effects.push(Effect::Open { request, path });
            request
        };
        self.echo(format!("Opening {}…", plan.path.display()));
        self.files.opening = Some(Opening { request, plan, note: None });
    }

    /// 選んでいるペインで開き、開いた後に `note` を伝える。
    pub(crate) fn open_noting(&mut self, path: PathBuf, note: String) {
        self.start_opening(OpenPlan::here(path));
        match &mut self.files.opening {
            Some(opening) => opening.note = Some(note),
            None => self.echo(note),
        }
    }

    /// 打ったのに、まだ渡していないものがあるかを知らせる。ある間は、裏で起きたことを尋ねない。
    pub fn note_held(&mut self, is_held: bool) {
        self.keyboard.is_held = is_held;
    }

    /// ファイルを開いている途中か。
    pub fn is_opening(&self) -> bool {
        self.files.is_opening() || self.is_reading()
    }

    /// 次の打鍵を、まだ渡してはいけないか。
    pub fn is_waiting(&self) -> bool {
        self.is_opening() || self.is_macro_waiting() || self.is_macro_choosing() || self.is_command_held()
    }

    /// 待っていることをすべてやめ、残りのマクロも捨てる。
    pub fn stop_waiting(&mut self) {
        if let Some(opening) = self.files.opening.take() {
            self.cancel(opening.request);
        }
        self.quit_plugin();
        self.stop_reading();
        self.drop_steps();
        self.keyboard.cancel();
        self.echo("Quit");
        self.stop_sweep();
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
        let mut is_lost = false;
        let (line, found) = match spot {
            Spot::At(at) => (text.line_of(at.at()), at.at()..at.at()),
            Spot::Line(line, columns) => {
                let line = (*line).min(text.line_count() - 1);
                let place = |col| text.offset_of(LineCol { line, col });
                (line, place(columns.start)..place(columns.end))
            }
            Spot::Found(line, columns) => match locate(text, std::slice::from_ref(line)).0.first() {
                Some(now) => {
                    let place = |col: usize| text.floor((now.start + col).min(now.end));
                    (text.line_of(now.start), place(columns.start)..place(columns.end))
                }
                None => {
                    is_lost = true;
                    let line = line.line.min(text.line_count() - 1);
                    let col = columns.start;
                    let at = text.offset_of(LineCol { line, col });
                    (line, at..at)
                }
            },
        };
        let at = found.start;
        let found = if found.is_empty() { text.line_range(line) } else { found };
        doc.leave_mark();
        doc.set_cursor(at);
        let locus = doc.buffer.span(found);
        self.display.locus = Some((id, locus));
        self.display.reveals.push(self.windows.target());
        if is_lost {
            self.echo("The line has changed since it was listed");
        }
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

    /// 別のペインを選ぶ。1 つしか無ければ、設定が無い限り `axis` に分ける。
    pub(crate) fn select_other_window(&mut self, axis: Axis) {
        self.remember_point();
        let axis = if self.settings().split_longest { self.longer_edge() } else { axis };
        let next = match self.windows.neighbor(1) {
            only if only == self.windows.target() => self.windows.split(axis),
            next => next,
        };
        self.windows.select(next);
    }

    /// 今のペインの、長いほうの辺を分ける向き。同じ長さなら、上下に分ける。
    fn longer_edge(&self) -> Axis {
        let target = self.windows.target();
        let rect = self.rects().into_iter().find(|(id, _)| *id == target).map(|(_, rect)| rect);
        if rect.is_some_and(|rect| rect.width > rect.height) { Axis::Row } else { Axis::Column }
    }

    pub(super) fn opened(&mut self, plan: OpenPlan, result: Result<LoadedFile, OpenError>) {
        self.notes.echo = None;
        if matches!(plan.usage, OpenUse::Sweep) {
            return self.sweep_opened(&plan.path, result);
        }
        let loaded = match (result, &plan.usage) {
            (Ok(loaded), _) => Some(loaded),
            // 起動するときや、落としたものは、名前を尋ねていない
            (Err(OpenError::NotFound), OpenUse::Visit { spot: None, .. })
                if let Err(reason) = paths::named(&plan.path) =>
            {
                return self.fail(reason);
            }
            // 中の行へ行くつもりなら、無いファイルを新しく作っても役に立たない
            (Err(OpenError::NotFound), OpenUse::Visit { spot: None, .. }) => None,
            (Err(OpenError::IsDirectory), OpenUse::Visit { .. }) => return self.visit_dir(plan.path),
            (Err(error), _) => return self.fail(failure(&plan.path, &error)),
        };
        match (plan.usage, loaded) {
            (OpenUse::Visit { read_only, pane, spot }, loaded) => {
                let id = self.add_file(&plan.path, loaded, read_only);
                self.visit(id, pane, spot.as_ref());
            }
            (OpenUse::Insert(id, at), Some(loaded)) => {
                // 読み終えるまでに、よそへ移っていたり、書き換えられなくなっていたりすることがある
                let inserted = self.with_doc(id, |doc| {
                    if doc.buffer.read_only {
                        return Err(READ_ONLY.to_owned());
                    }
                    doc.push_mark();
                    doc.replace_to(at.at()..at.at(), &loaded.content, EditKind::Paste, at.at());
                    Ok(())
                });
                match inserted.unwrap_or(Err(GONE.into())) {
                    Ok(()) => self.display.reveals.extend(self.window_on(id)),
                    Err(reason) => self.fail(reason),
                }
            }
            (OpenUse::Workspace, Some(loaded)) => self.workspace_loaded(&plan.path, &loaded),
            // 読み直しの返事は `read_again` に届く
            (OpenUse::Revert(_) | OpenUse::Sweep, _) | (OpenUse::Insert(..) | OpenUse::Workspace, None) => {}
        }
    }

    /// 読んだファイルのバッファ。名前だけのバッファがあれば、それに入れる。
    pub(crate) fn add_file(&mut self, path: &Path, loaded: Option<LoadedFile>, read_only: bool) -> BufferId {
        let id = self.buffer_visiting(path).unwrap_or_else(|| self.add_unread(path));
        if self.buffers[id].is_unread {
            self.read_into(id, loaded, read_only);
        }
        id
    }

    /// 名前だけのバッファに、読んだ内容を入れる。`None` なら、まだ無いファイル。
    pub(crate) fn read_into(&mut self, id: BufferId, loaded: Option<LoadedFile>, read_only: bool) {
        let place = self.buffers.get(id).and_then(|b| self.place_in(b.path.as_deref()?));
        if let Some(path) = self.buffers.get(id).and_then(|b| b.path.clone()) {
            self.note_reached(&path);
        }
        let Some(buffer) = self.buffers.get_mut(id) else { return };
        (buffer.is_unread, buffer.read_only) = (false, read_only);
        let mut message = None;
        let is_found = loaded.is_some();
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
        if let Some(at) = place.filter(|at| at.line < buffer.text().line_count()) {
            buffer.last_point = buffer.text().offset_of(at);
        }
        if is_found {
            self.registers.open(id, buffer, &self.env);
        }
        // 読む前から見えていたペインも、覚えていた位置から始める
        self.display.reveals.extend(self.windows.restart(id, buffer));
        message.into_iter().for_each(|m| self.echo(m));
    }

    /// 使う人が頼んだ読み直しの返事。
    fn read_again(&mut self, answer: Answer) {
        let Reply::Reloaded(result) = answer.reply else { return };
        let Some(opening) = self.files.opening.take_if(|o| o.request == answer.request) else { return };
        let OpenUse::Revert(id) = opening.plan.usage else { return };
        self.notes.echo = None;
        self.display.reveal = true;
        let loaded = match result {
            Ok(loaded) => loaded,
            Err(error) => return self.fail(failure(&opening.plan.path, &error)),
        };
        if self.buffers.get(id).is_some() && !self.fits(id, &loaded) {
            // 待つ間に、外から編集された
            return self.start_opening(opening.plan);
        }
        let is_mixed = loaded.content.is_mixed;
        let locked = self.replace_with(id, loaded);
        let Some(buffer) = self.buffers.get(id) else { return };
        let ending = buffer.line_ending;
        self.echo(locked.unwrap_or_else(|| if is_mixed { mixed(ending) } else { "Reverted buffer".into() }));
    }

    /// 読み直しを頼んだときから、本文が変わっていないか。変わっていれば、頼み直す。
    pub(crate) fn fits(&self, id: BufferId, loaded: &LoadedFile<Box<Revision>>) -> bool {
        self.buffers.get(id).is_some_and(|b| b.is_at(&loaded.content.basis))
    }

    /// 読み直した内容にする。これで書き換えられなくなったら、その知らせを返す。ほかの知らせより大事。
    #[must_use]
    pub(crate) fn replace_with(&mut self, id: BufferId, loaded: LoadedFile<Box<Revision>>) -> Option<String> {
        let buffer = self.buffers.get_mut(id)?;
        self.windows.reload(id, buffer, *loaded.content, loaded.encoding);
        (buffer.stamp, buffer.outside) = (Some(loaded.stamp), Outside::Same);
        // ファイルの都合が変わらなければ、使う人が決めたままにする
        let is_locked = loaded.read_only || loaded.lossy;
        if std::mem::replace(&mut buffer.is_locked, is_locked) == is_locked {
            return None;
        }
        buffer.read_only = is_locked;
        let why = if loaded.lossy {
            format!("some bytes are not valid {}", buffer.encoding)
        } else {
            "the file is read-only".into()
        };
        is_locked.then(|| format!("Reloaded {} read-only: {why}", buffer.name))
    }

    pub(crate) fn is_saving(&self, id: BufferId) -> bool {
        self.files.saving.iter().any(|s| s.buffer == id)
    }
}

fn failure(path: &Path, error: &OpenError) -> String {
    let shown = path.display();
    match error {
        OpenError::NotFound => format!("File not found: {shown}"),
        OpenError::IsDirectory => format!("{shown} is a directory"),
        OpenError::Other(reason) => format!("Cannot open {shown}: {reason}"),
    }
}

fn mixed(ending: LineEnding) -> String {
    format!("Mixed line endings; saving will use {} everywhere", ending.label())
}

//! ファイルを開く、読み直す、ほかのファイルを差し込む。

use std::path::{Path, PathBuf};

use text::LineEnding;

use super::{OpenPlan, OpenUse, Opening, Pane, Spot};
use crate::editor::Editor;
use crate::event::{Effect, LoadedFile, OpenError};
use crate::input::dispatch::Step;
use crate::model::buffer::{BufferId, Outside};
use crate::model::undo::EditKind;
use crate::outside::paths;
use crate::window::layout::{Axis, WindowId};

impl Editor {
    /// ファイルを開く。もう開いていれば、そのバッファを表示する。
    pub fn open(&mut self, path: impl Into<PathBuf>) {
        self.start_opening(OpenPlan::here(path.into()));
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
        self.is_opening() || self.is_macro_waiting()
    }

    /// 待っていることをすべてやめ、残りのマクロも捨てる。
    pub fn stop_waiting(&mut self) {
        self.files.opening = None;
        self.quit_plugin();
        self.stop_reading();
        self.drop_steps();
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

    pub(super) fn opened(&mut self, plan: OpenPlan, result: Result<LoadedFile, OpenError>) {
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
                // 読み終えるまでに、上書きしてよいかなどを尋ね始めていることがある
                let mut doc = self.pane();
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
}

fn mixed(ending: LineEnding) -> String {
    format!("Mixed line endings; saving will use {} everywhere", ending.label())
}

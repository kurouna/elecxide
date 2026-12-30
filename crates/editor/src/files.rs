//! 開く・保存・終了の進行。実際の読み書きは `Effect` で頼み、返事を `HostEvent` で受け取る。

use std::path::{Path, PathBuf};

use crate::buffer::{Buffer, BufferId};
use crate::dispatch::Step;
use crate::editor::Editor;
use crate::event::{
    Effect, HostEvent, LoadedFile, OpenError, Request, SaveError, SaveGuard, SaveRequest, SavedFile,
};
use crate::highlight::Highlights;
use crate::host::Host;
use crate::layout::Axis;
use crate::paths;
use crate::undo::{EditKind, SavePoint};

/// 読んだ内容の使い道。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpenUse {
    Visit {
        read_only: bool,
        other_window: bool,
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
    /// 書いている間にもう一度保存した。書き終わったら続けて書く。
    again: bool,
}

impl Editor {
    /// ファイルを開く。もう開いていれば、そのバッファを表示する。
    pub fn open(&mut self, path: impl Into<PathBuf>) {
        let usage = OpenUse::Visit { read_only: false, other_window: false };
        self.start_opening(OpenPlan { path: path.into(), usage });
    }

    /// 相対パスの基準。今のファイルのフォルダ、無ければ起動したフォルダ。
    pub(crate) fn base_dir(&self) -> PathBuf {
        self.buffer().dir().unwrap_or(&self.env.current_dir).to_owned()
    }

    pub(crate) fn buffer_visiting(&self, path: &Path) -> Option<BufferId> {
        self.buffers
            .iter()
            .find(|(_, b)| b.path.as_deref().is_some_and(|p| paths::same_file(p, path, &self.env)))
            .map(|(id, _)| *id)
    }

    pub(crate) fn start_opening(&mut self, plan: OpenPlan) {
        if self.opening.is_some() {
            return self.steps.push_back(Step::Open(plan));
        }
        if let OpenUse::Visit { read_only, other_window } = plan.usage
            && let Some(id) = self.buffer_visiting(&plan.path)
        {
            if read_only && let Some(buffer) = self.buffers.get_mut(&id) {
                buffer.read_only = true;
            }
            return self.visit(id, other_window);
        }
        let request = self.request();
        self.echo(format!("Opening {}…", plan.path.display()));
        self.effects.push(Effect::Open { request, path: plan.path.clone() });
        self.opening = Some(Opening { request, plan });
    }

    pub(crate) fn cancel_opening(&mut self) {
        self.opening = None;
        self.steps.clear();
        self.cancel_keys();
        self.echo("Quit");
    }

    fn visit(&mut self, id: BufferId, other_window: bool) {
        let before = self.windows.configuration();
        if other_window {
            self.select_other_window();
        }
        self.show_buffer(id);
        self.windows.record(before);
    }

    /// 別のペインを選ぶ。1 つしか無ければ分ける。
    pub(crate) fn select_other_window(&mut self) {
        self.remember_point();
        let next = match self.windows.neighbor(1) {
            only if only == self.windows.active() => self.windows.split(Axis::Row),
            next => next,
        };
        self.windows.select(next);
    }

    pub(crate) fn host_event(&mut self, event: HostEvent, host: &mut dyn Host) {
        match event {
            HostEvent::Opened(request, result) => {
                if let Some(opening) = self.opening.take_if(|o| o.request == request) {
                    self.reveal = true;
                    self.opened(opening.plan, result);
                }
            }
            HostEvent::Saved(request, result) => {
                if let Some(at) = self.saving.iter().position(|s| s.request == request) {
                    let saving = self.saving.remove(at);
                    self.saved(saving, result, host);
                }
            }
            HostEvent::Listed(request, mut entries) => {
                entries.sort_by_key(|e| (!e.is_dir, e.name.to_lowercase()));
                if let Some(mb) = &mut self.minibuffer
                    && let Some(listing) = mb.listing.as_mut().filter(|l| l.request == request)
                {
                    listing.entries = entries;
                    mb.completed_at = None;
                }
            }
            HostEvent::Highlighted { buffer, seq, range: _, spans } => {
                if self.buffers.contains_key(&buffer) {
                    self.highlights.insert(buffer, Highlights::new(seq, spans));
                }
            }
            HostEvent::Edits(edits) => {
                self.reveal = true;
                if let Err(reason) = self.apply_edits(edits) {
                    self.fail(reason);
                }
            }
            HostEvent::Message(message) => self.echo(message),
            HostEvent::CloseRequested => {
                self.close_minibuffer();
                self.finish_search();
                self.replacing = None;
                self.cancel_keys();
                if let Some(quit) = self.catalog.get("quit") {
                    self.run(quit, None, Vec::new(), host);
                }
            }
        }
    }

    // --- 開く ---

    fn opened(&mut self, plan: OpenPlan, result: Result<LoadedFile, OpenError>) {
        self.echo = None;
        let shown = plan.path.display().to_string();
        let loaded = match (result, plan.usage) {
            (Ok(loaded), _) => Some(loaded),
            (Err(OpenError::NotFound), OpenUse::Visit { .. }) => None,
            (Err(OpenError::NotFound), _) => return self.fail(format!("File not found: {shown}")),
            (Err(OpenError::IsDirectory), _) => return self.fail(format!("{shown} is a directory")),
            (Err(OpenError::Other(reason)), _) => return self.fail(format!("Cannot open {shown}: {reason}")),
        };
        match (plan.usage, loaded) {
            (OpenUse::Visit { read_only, other_window }, loaded) => {
                let id = self.add_file(&plan.path, loaded, read_only);
                self.visit(id, other_window);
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

    fn add_file(&mut self, path: &Path, loaded: Option<LoadedFile>, read_only: bool) -> BufferId {
        let is_new = loaded.is_none();
        let content = loaded.as_ref().map(|l| l.content.clone()).unwrap_or_default();
        let mut buffer = Buffer::new("", content, self.env.line_ending, self.options.max_undo);
        buffer.set_path(path.to_owned());
        buffer.name = self.unique_name(&buffer.name, None);
        buffer.read_only = read_only;
        if let Some(loaded) = loaded {
            buffer.encoding = loaded.encoding;
            buffer.stamp = Some(loaded.stamp);
            buffer.read_only |= loaded.read_only || loaded.lossy;
            if loaded.lossy {
                self.echo(format!("Some bytes are not valid {}; opened read-only", buffer.encoding));
            }
        }
        if is_new {
            self.echo("(New file)");
        }
        self.add_buffer(buffer)
    }

    fn reverted(&mut self, id: BufferId, loaded: LoadedFile) {
        let max_undo = self.options.max_undo;
        let Some(buffer) = self.buffers.get_mut(&id) else { return };
        let point = self.windows.active_view().cursor;
        buffer.reset(loaded.content, max_undo);
        buffer.encoding = loaded.encoding;
        buffer.stamp = Some(loaded.stamp);
        buffer.read_only = loaded.read_only || loaded.lossy;
        self.highlights.remove(&id);
        if self.view().buffer == id {
            self.doc().set_cursor(point);
        }
        self.echo("Reverted buffer");
    }

    // --- 保存 ---

    /// 保存を始める。`path` を変えると、書けた後にそのファイルのバッファになる。
    pub(crate) fn save(&mut self, id: BufferId, path: PathBuf, overwrite: bool) {
        let request = self.request();
        let Some(buffer) = self.buffers.get_mut(&id) else { return };
        if let Some(saving) = self.saving.iter_mut().find(|s| s.buffer == id && s.path == path) {
            saving.again = true;
            return;
        }
        let guard = match buffer.stamp {
            _ if overwrite => SaveGuard::Overwrite,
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
        self.saving.push(Saving { request, buffer: id, path, point, again: false });
    }

    fn saved(&mut self, saving: Saving, result: Result<SavedFile, SaveError>, host: &mut dyn Host) {
        let Saving { buffer: id, path, point, again, .. } = saving;
        let shown = path.display().to_string();
        let reason = match result {
            Ok(file) => {
                let renamed = self.buffers.get(&id).is_some_and(|b| b.path.as_ref() != Some(&path));
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let name = self.unique_name(&name, Some(id));
                if let Some(buffer) = self.buffers.get_mut(&id) {
                    if renamed {
                        buffer.set_path(path.clone());
                        buffer.name = name;
                        self.highlights.remove(&id);
                    }
                    buffer.stamp = Some(file.stamp);
                    buffer.encoding = file.encoding;
                    buffer.mark_saved(point);
                }
                if again {
                    return self.save(id, path, false);
                }
                return self.echo(format!("Wrote {shown}"));
            }
            Err(SaveError::Conflict) if self.minibuffer.is_none() => {
                self.quitting = false;
                self.conflict = Some((id, path));
                if let Some(command) = self.catalog.get("overwrite-changed-file") {
                    self.run(command, None, Vec::new(), host);
                }
                return;
            }
            Err(SaveError::Conflict) => "the file changed on disk".to_owned(),
            Err(SaveError::Unencodable(chars)) => {
                let encoding = self.buffers.get(&id).map_or("", |b| b.encoding.as_str());
                let chars: String = chars.into_iter().collect();
                format!("{encoding} cannot encode {chars} (M-x set-encoding)")
            }
            Err(SaveError::Other(reason)) => reason,
        };
        self.quitting = false;
        self.echo(format!("Not saved: {shown}: {reason}"));
    }

    /// 未保存のバッファ。
    pub(crate) fn modified(&self) -> Vec<BufferId> {
        self.buffers.iter().filter(|(_, b)| b.is_modified()).map(|(id, _)| *id).collect()
    }

    /// 未保存のバッファをすべて保存する。ファイルの無いバッファがあれば、どれも保存しない。
    pub(crate) fn save_modified(&mut self) -> Result<usize, String> {
        let modified = self.modified();
        if let Some(b) = modified.iter().map(|id| &self.buffers[id]).find(|b| b.path.is_none()) {
            return Err(format!("{} has no file; save it with C-x C-w first", b.name));
        }
        for id in &modified {
            if let Some(path) = self.buffers[id].path.clone() {
                self.save(*id, path, false);
            }
        }
        Ok(modified.len())
    }
}

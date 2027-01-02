//! 保存と、それを待つ終了。

use std::path::{Path, PathBuf};

use constants::files::QUESTION_PAUSE;

use super::{Conflict, Quitting, Renaming, Saves, Saving};
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{Effect, SaveError, SaveGuard, SaveRequest, SavedFile};
use crate::model::buffer::{BufferId, Outside};
use crate::outside::host::Host;

impl Editor {
    /// 今は保存できない訳。
    pub(crate) fn check_savable(&self, id: BufferId) -> Result<(), String> {
        let Some(buffer) = self.buffers.get(id) else { return Ok(()) };
        let is_in = |r: &Renaming| {
            buffer.path.as_ref().is_some_and(|p| paths::below(p, &r.from, &self.env).is_some())
        };
        if self.files.renaming.iter().any(is_in) {
            // 前の名前で書くと、変えたばかりのファイルが 2 つになる
            return Err("Not saved: the file is being renamed".into());
        }
        if buffer.is_unread {
            return Err("Not saved: the file is not read yet".into());
        }
        Ok(())
    }

    /// 保存を始める。`path` を変えると、書けた後にそのファイルのバッファになる。
    pub(crate) fn save(&mut self, id: BufferId, path: PathBuf, how: Saves) -> Result<(), String> {
        self.check_savable(id)?;
        let is_renamed = self.buffers.get(id).is_some_and(|b| b.path.as_ref() != Some(&path));
        if is_renamed && self.is_taken(&path, id) {
            // 同じファイルのバッファが 2 つになると、後で保存したほうが、もう片方の編集を消す
            let name = path.file_name().unwrap_or(path.as_os_str()).display();
            return Err(format!(
                "Not saved: {name} is open in another buffer (save under another name, or close that one)"
            ));
        }
        // 書く前の中身を読んでも、もう使えない
        self.stop_loading(id);
        let request = self.request();
        let is_same = |other: &PathBuf| paths::same_file(other, &path, &self.env);
        let Some(buffer) = self.buffers.get_mut(id) else { return Ok(()) };
        if let Some(saving) = self.files.saving.iter_mut().find(|s| s.buffer == id && is_same(&s.path)) {
            if how != Saves::Unasked {
                (saving.again, saving.how) = (true, how);
            }
            return Ok(());
        }
        let guard = match buffer.stamp {
            _ if how == Saves::Overwriting => SaveGuard::Overwrite,
            Some(stamp) if buffer.path.as_ref().is_some_and(is_same) => SaveGuard::Unchanged(stamp),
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

    pub(super) fn saved(&mut self, saving: Saving, result: Result<SavedFile, SaveError>) {
        let Saving { buffer: id, path, point, typed, how, again, .. } = saving;
        let shown = path.display().to_string();
        let reason = match result {
            Ok(file) => {
                let is_renamed = self.buffers.get(id).is_some_and(|b| b.path.as_ref() != Some(&path));
                let is_moved = self.buffers.get(id).and_then(|b| b.path.as_ref());
                let is_moved = is_moved.is_none_or(|old| !paths::same_file(old, &path, &self.env));
                if is_renamed {
                    self.set_path(id, path.clone());
                }
                if let Some(buffer) = self.buffers.get_mut(id) {
                    // 書けたのだから、前のファイルの都合は残らない。今の中身は、書いたとおりに読める
                    buffer.is_locked = false;
                    buffer.read_only &= !is_moved;
                    buffer.stamp = Some(file.stamp);
                    buffer.outside = Outside::Same;
                    buffer.mark_saved(point);
                }
                if how == Saves::Unasked {
                    return self.echo(format!("Auto-saved {shown}"));
                }
                self.note_recent(id);
                if again && let Err(reason) = self.save(id, path, Saves::Asked) {
                    self.files.save_failed();
                    return self.echo(reason);
                }
                return self.echo(format!("Wrote {shown}"));
            }
            Err(SaveError::Conflict) if how == Saves::Unasked => {
                return self.mark_outside(id, Outside::Changed);
            }
            // もう無いバッファのことは尋ねない
            Err(SaveError::Conflict) if self.buffers.get(id).is_none() => "it changed on disk".into(),
            Err(SaveError::Conflict) => {
                self.files.save_failed();
                self.files.quiet_at = Some(typed);
                let overwrite = |e: &mut Self, id, path| e.save(id, path, Saves::Overwriting);
                return self.ask_to_overwrite(Conflict { buffer: id, path, overwrite });
            }
            Err(SaveError::Unencodable(chars)) => {
                let encoding = self.buffers.get(id).map_or("", |b| b.encoding.as_str());
                let chars: String = chars.into_iter().collect();
                format!("{encoding} cannot encode {chars} (M-x set-encoding)")
            }
            Err(SaveError::Other(reason)) => reason,
        };
        self.files.save_failed();
        self.echo(format!("Not saved: {shown}: {reason}"));
    }

    /// ほかのバッファのファイルか。別の名前で保存している途中のものも、書けばそのバッファのファイルになる。
    fn is_taken(&self, path: &Path, by: BufferId) -> bool {
        let is_going = |s: &Saving| s.buffer != by && paths::same_file(&s.path, path, &self.env);
        self.buffer_visiting(path).is_some_and(|other| other != by) || self.files.saving.iter().any(is_going)
    }

    /// 今のバッファを保存する先。別の名前で保存している途中なら、その新しい名前。
    pub(crate) fn destination(&self, id: BufferId) -> Option<PathBuf> {
        let saving = self.files.saving.iter().rev().find(|s| s.buffer == id).map(|s| s.path.clone());
        saving.or_else(|| self.buffers.get(id)?.path.clone())
    }

    /// 上書きしてよいか、手が空いたら尋ねる。
    pub(crate) fn ask_to_overwrite(&mut self, conflict: Conflict) {
        self.files.conflicts.push_back(conflict);
    }

    /// 上書きしてよいか尋ねる。打っている間は、打ちかけの文字が答えにならないよう、止まるまで待つ。
    pub(crate) fn ask_about_conflicts(&mut self, host: &mut dyn Host) {
        let k = &self.keyboard;
        if k.is_held || !k.preedit.text.is_empty() {
            // 待たされている打鍵も変換中の文字も、問いを見ずに打ったもの。届き終えてから、止まるのを待ち直す
            self.files.quiet_at = None;
            return;
        }
        let (typed, is_free) = (k.typed, self.mode.is_edit() && k.pending.is_empty() && k.steps.is_empty());
        if !is_free || self.files.conflicts.is_empty() {
            return;
        }
        if self.files.quiet_at == Some(typed) {
            self.run_named("overwrite-changed-file", Vec::new(), host);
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
    pub(crate) fn take_conflict(&mut self) -> Option<Conflict> {
        self.files.quiet_at = Some(self.keyboard.typed);
        self.files.conflicts.pop_front()
    }

    /// 未保存のバッファ。
    pub(crate) fn modified(&self) -> Vec<BufferId> {
        self.buffers.iter().filter(|(_, b)| b.is_modified()).map(|(id, _)| id).collect()
    }

    /// `dir` の下のファイルのうち、書き換えて保存していないもの。ディスクを読む相手に渡す前に尋ねる。
    pub(crate) fn modified_below(&self, dir: &Path) -> Vec<BufferId> {
        let is_below = |id: &BufferId| {
            let path = self.buffers.get(*id).and_then(|b| b.path.as_ref());
            path.is_some_and(|path| paths::below(path, dir, &self.env).is_some())
        };
        self.modified().into_iter().filter(is_below).collect()
    }

    /// 書き換えたバッファの名前を、尋ねる文に入れる形で返す。
    pub(crate) fn modified_names(&self) -> String {
        self.names(&self.modified())
    }

    pub(crate) fn names(&self, ids: &[BufferId]) -> String {
        ids.iter().map(|id| self.buffers[*id].name.as_str()).collect::<Vec<_>>().join(", ")
    }

    /// 未保存のバッファをすべて保存する。保存できないバッファがあれば、どれも保存しない。
    pub(crate) fn save_modified(&mut self) -> Result<usize, String> {
        self.save_buffers(&self.modified())
    }

    /// すべて保存する。保存できないバッファがあれば、どれも保存しない。
    pub(crate) fn save_buffers(&mut self, modified: &[BufferId]) -> Result<usize, String> {
        let place = |id: &BufferId| {
            self.check_savable(*id)?;
            let path = self.destination(*id);
            let no_file = || format!("{} has no file; save it with C-x C-w first", self.buffers[*id].name);
            Ok((*id, path.ok_or_else(no_file)?))
        };
        let places = modified.iter().map(place).collect::<Result<Vec<_>, String>>()?;
        for (id, path) in places {
            self.save(id, path, Saves::Asked)?;
        }
        Ok(modified.len())
    }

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
        if let Some(why) = self.holds_quit() {
            if self.files.quitting.is_some() {
                self.echo(why);
            }
            return;
        }
        let Some(Quitting { discarded }) = self.files.quitting.take() else { return };
        let is_kept = |id: &BufferId| !discarded.contains(&(*id, self.buffers[*id].log().seq()));
        let left: Vec<_> = self.modified().into_iter().filter(is_kept).collect();
        if !left.is_empty() {
            return self.echo(format!("Not exiting: {} has unsaved changes", self.names(&left)));
        }
        self.note_all();
        self.effects.push(Effect::Quit);
    }

    /// 次に始めるときのために、開いているものと、見ていた所を覚える。
    fn note_all(&mut self) {
        let all: Vec<_> = self.buffers.ids().collect();
        self.note_places(&all);
        self.note_session();
        self.note_registers();
    }

    /// 終えずに、ウィンドウだけを隠す。隠れたまま終わらされることもある。
    pub(crate) fn hide(&mut self) {
        self.note_all();
        self.effects.push(Effect::Hide);
    }

    /// 保存していないものがあるか。
    pub fn has_unsaved(&self) -> bool {
        self.buffers.iter().any(|(_, b)| b.is_modified())
    }
}

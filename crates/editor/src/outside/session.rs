//! 前に終えたときの、開いていたファイルと画面の分け方を取り戻す。
//!
//! 起動したときに読むのは、見えるファイルだけ。残りはタブに名前だけを出しておき、見せるときに読む。
//! ファイルがいくつあっても、起動の速さもメモリも変わらない。

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{OpenError, Reply};
use crate::model::buffer::{Buffer, BufferId};
use crate::outside::jobs::Answer;
use crate::window::layout::{Axis, Content, Layout, Weight, WindowId};

const SESSION: &str = "session";

#[derive(Debug, Default)]
pub(crate) struct SavedSession {
    /// 覚えるか。ファイルを指定して起動したときは、前の状態に手を付けない。
    is_kept: bool,
    /// 最後に書き残したもの。
    written: Value,
    /// 読めなかったファイル。つながっていないだけかもしれないので、次も試す。
    unreached: Vec<String>,
}

impl Editor {
    /// 前に終えたときの状態に戻し、この後は変わるたびに覚える。ファイルを指定せずに起動したときに呼ぶ。
    pub fn restore_session(&mut self, state: &Map<String, Value>) {
        self.session.is_kept = true;
        let Some(saved) = state.get(SESSION).filter(|_| self.settings().desktop_save) else { return };
        let files = saved.get("files").and_then(Value::as_array).into_iter().flatten();
        let files: Vec<_> = files.filter_map(Value::as_str).map(PathBuf::from).collect();
        for path in files.iter().filter(|p| p.is_absolute()) {
            if self.buffer_visiting(path).is_none() {
                self.add_unread(path);
            }
        }
        let mut shown = Vec::new();
        let Some(layout) = saved.get("layout").and_then(|l| self.parse_layout(l, &mut shown)) else { return };
        let focus = saved.get("focus").and_then(Value::as_u64).unwrap_or(0) as usize;
        let views = shown.iter().map(|id| (*id, &self.buffers[*id])).collect();
        self.windows.arrange(&layout, views, focus);
        self.buffers.touch(self.windows.target_view().buffer);
        self.session.written = saved.clone();
        // ウィンドウができるのを待たずに読み始める
        self.read_shown();
    }

    /// 開けたので、ほかと同じ扱いに戻す。残すと、閉じても次に出てくる。
    pub(crate) fn note_reached(&mut self, path: &Path) {
        self.session.unreached.retain(|missed| !paths::same_file(Path::new(missed), path, &self.env));
    }

    /// 今の状態を、前と違っていれば覚える。
    pub(crate) fn note_session(&mut self) {
        if !self.session.is_kept || !self.settings().desktop_save {
            return;
        }
        let tabs = self.buffers.tabs().iter().map(|id| &self.buffers[*id]);
        let mut files: Vec<_> = tabs.filter_map(kept_path).collect();
        files.extend(self.session.unreached.iter().cloned());
        let focus = self.windows.ids().iter().position(|w| *w == self.windows.target());
        let layout = self.layout_value(self.windows.layout());
        let session = json!({ "files": files, "layout": layout, "focus": focus });
        if session != self.session.written {
            self.session.written = session.clone();
            self.remember_state(SESSION, session);
        }
    }

    fn layout_value(&self, layout: &Layout) -> Value {
        match &layout.content {
            Content::Window(id) => {
                let buffer = self.windows.view(*id).map(|v| &self.buffers[v.buffer]);
                json!({ "weight": layout.weight.get(), "file": buffer.and_then(kept_path) })
            }
            Content::Split(axis, children) => {
                let children: Vec<_> = children.iter().map(|c| self.layout_value(c)).collect();
                let name = if *axis == Axis::Row { "row" } else { "column" };
                json!({ "weight": layout.weight.get(), name: children })
            }
        }
    }

    /// ペインの番号は、`shown` の何番目か。
    fn parse_layout(&mut self, value: &Value, shown: &mut Vec<BufferId>) -> Option<Layout> {
        let weight = value.get("weight").and_then(Value::as_f64);
        let weight = weight.map_or(Weight::default(), |weight| Weight::new(weight as f32));
        for (name, axis) in [("row", Axis::Row), ("column", Axis::Column)] {
            if let Some(children) = value.get(name).and_then(Value::as_array).filter(|c| c.len() > 1) {
                let children = children.iter().map(|c| self.parse_layout(c, shown)).collect::<Option<_>>()?;
                return Some(Layout { weight, content: Content::Split(axis, children) });
            }
        }
        // ネットワークの上のファイルは名前だけを出しておき、使う人が選んだときに読む
        let file = value.get("file")?.as_str().filter(|path| !paths::is_network(path));
        let file = file.and_then(|path| self.buffer_visiting(Path::new(path)));
        shown.push(file.unwrap_or_else(|| self.scratch()));
        Some(Layout { weight, content: Content::Window(WindowId(shown.len() as u32 - 1)) })
    }

    // --- 名前だけのバッファ ---

    /// 名前だけを出しておくバッファ。
    pub(crate) fn add_unread(&mut self, path: &Path) -> BufferId {
        let mut buffer = Buffer::unread(path.to_owned(), self.env.line_ending);
        buffer.name = self.buffers.unique_name(&buffer.name, None);
        self.buffers.add(buffer)
    }

    /// 見えているのにまだ読んでいないファイルを読む。
    pub(crate) fn read_shown(&mut self) {
        let shown = self.windows.ids().into_iter().filter_map(|w| Some(self.windows.view(w)?.buffer));
        for id in shown.collect::<Vec<_>>() {
            let Some(path) = self.buffers[id].path.clone().filter(|_| self.buffers[id].is_unread) else {
                continue;
            };
            self.load(id, path, |e, answer, _| e.arrived(answer));
        }
    }

    fn arrived(&mut self, answer: Answer) {
        let (Some(id), Reply::Loaded(result)) = (answer.owner, answer.reply) else { return };
        // 待つ間に、使う人が開いたかもしれない
        if self.buffers.get(id).is_none_or(|b| !b.is_unread) {
            return;
        }
        match result {
            Ok(loaded) => self.read_into(id, Some(loaded), false),
            Err(error) => {
                let path = self.buffers[id].path.clone().unwrap_or_default();
                if let OpenError::Other(_) = error {
                    self.session.unreached.push(path.to_string_lossy().into_owned());
                }
                self.remove_buffer(id);
                self.echo(match error {
                    OpenError::NotFound => format!("{} is no longer on disk", path.display()),
                    OpenError::IsDirectory => format!("{} is now a directory", path.display()),
                    OpenError::Other(reason) => format!("Cannot open {}: {reason}", path.display()),
                });
            }
        }
    }

    /// 選んでいるファイルを、これから読むところか。
    pub(crate) fn is_reading(&self) -> bool {
        self.buffers[self.windows.target_view().buffer].is_unread
    }

    /// 読むのを待たない。名前だけのバッファは消す。
    pub(crate) fn stop_reading(&mut self) {
        let id = self.windows.target_view().buffer;
        if self.buffers[id].is_unread {
            self.remove_buffer(id);
        }
    }
}

/// 覚えておくパス。まだ書いていない新しいファイルは、次に開いても何も無い。
fn kept_path(buffer: &Buffer) -> Option<String> {
    let path = buffer.path.as_ref().filter(|_| buffer.stamp.is_some() || buffer.is_unread)?;
    Some(path.to_string_lossy().into_owned())
}

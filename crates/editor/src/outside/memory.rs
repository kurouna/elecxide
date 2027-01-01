//! 次に起動したときも覚えていること。最近のファイル、ブックマーク、前にいた位置。

use std::path::Path;

use constants::files::{RECENT_MAX, SAVED_PLACES_MAX};
use serde_json::{Map, Value, json};
use text::LineCol;

use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{Effect, Store};
use crate::model::buffer::BufferId;

const RECENT: &str = "recentFiles";
const BOOKMARKS: &str = "bookmarks";
const PLACES: &str = "savedPlaces";

/// どれも新しいものが先。
#[derive(Debug, Default)]
pub(crate) struct Memory {
    pub recent: Vec<String>,
    pub bookmarks: Vec<String>,
    /// 最近のファイルかブックマークが変わるたびに増える。
    pub version: u64,
    places: Vec<Place>,
}

/// ファイルの中の位置。
#[derive(Clone, Debug)]
pub(crate) struct Place {
    pub path: String,
    pub at: LineCol,
}

impl Place {
    pub fn name(&self) -> String {
        paths::name_of(Path::new(&self.path))
    }

    pub fn read(value: &Value) -> Option<Self> {
        let number = |key| usize::try_from(value.get(key)?.as_u64()?).ok();
        let path = value.get("path")?.as_str().filter(|path| is_whole(path))?.to_owned();
        Some(Self { path, at: LineCol { line: number("line")?, col: number("column")? } })
    }

    pub fn write(&self) -> Map<String, Value> {
        let Self { path, at } = self;
        Map::from_iter([
            ("path".into(), json!(path)),
            ("line".into(), json!(at.line)),
            ("column".into(), json!(at.col)),
        ])
    }
}

/// 覚えるのは、いつも絶対パス。ほかのものは、起動した所によって違うファイルになる。
fn is_whole(path: &str) -> bool {
    Path::new(path).is_absolute()
}

impl Editor {
    /// 前に覚えたことを受け取る。読めない所は、無かったものとする。
    pub fn restore(&mut self, state: &Map<String, Value>) {
        let list = |key| state.get(key).and_then(Value::as_array).into_iter().flatten();
        let paths =
            |key| list(key).filter_map(Value::as_str).filter(|p| is_whole(p)).map(str::to_owned).collect();
        self.memory = Memory {
            recent: paths(RECENT),
            bookmarks: paths(BOOKMARKS),
            version: self.memory.version + 1,
            places: list(PLACES).filter_map(Place::read).collect(),
        };
        self.restore_folders(state);
        self.restore_panels(state);
        self.restore_prompts(state);
        self.restore_registers(state);
    }

    pub(crate) fn remember_state(&mut self, key: &'static str, value: Value) {
        self.effects.push(Effect::Remember { store: Store::State, key, value });
    }

    fn is_same(&self, a: &str, b: &Path) -> bool {
        paths::same_file(Path::new(a), b, &self.env)
    }

    /// 開いたか保存したファイルを、最近のものの先頭にする。
    pub(crate) fn note_recent(&mut self, id: BufferId) {
        let Some(buffer) = self.buffers.get(id).filter(|b| b.stamp.is_some()) else { return };
        let Some(path) = buffer.path.clone() else { return };
        self.note_recent_file(&path);
    }

    pub(crate) fn note_recent_file(&mut self, path: &Path) {
        if self.memory.recent.first().is_some_and(|first| self.is_same(first, path)) {
            return;
        }
        let mut recent = std::mem::take(&mut self.memory.recent);
        recent.retain(|p| !self.is_same(p, path));
        recent.insert(0, path.to_string_lossy().into_owned());
        recent.truncate(RECENT_MAX);
        self.memory.recent = recent;
        self.memory.version += 1;
        self.remember_state(RECENT, json!(self.memory.recent));
    }

    /// 今いる位置を覚える。先頭にいるなら、覚えるまでもない。
    pub(crate) fn note_places(&mut self, ids: &[BufferId]) {
        if !self.settings().save_place {
            return;
        }
        self.remember_point();
        let mut changed = false;
        for id in ids {
            let Some(buffer) = self.buffers.get(*id).filter(|b| b.stamp.is_some()) else { continue };
            let Some(path) = buffer.path.clone() else { continue };
            let at = buffer.text().line_col(buffer.last_point);
            let mut places = std::mem::take(&mut self.memory.places);
            let before = places.len();
            places.retain(|p| !self.is_same(&p.path, &path));
            changed |= places.len() != before || buffer.last_point > 0;
            if at != LineCol::default() {
                let path = path.to_string_lossy().into_owned();
                places.insert(0, Place { path, at });
                places.truncate(SAVED_PLACES_MAX);
            }
            self.memory.places = places;
        }
        if changed {
            let places = self.memory.places.iter().map(|p| Value::Object(p.write())).collect();
            self.remember_state(PLACES, Value::Array(places));
        }
    }

    /// 前に開いていたときの位置。
    pub(crate) fn place_in(&self, path: &Path) -> Option<LineCol> {
        let places = self.memory.places.iter().filter(|_| self.settings().save_place);
        places.into_iter().find(|p| self.is_same(&p.path, path)).map(|p| p.at)
    }

    pub(crate) fn is_bookmarked(&self, path: &Path) -> bool {
        self.memory.bookmarks.iter().any(|b| self.is_same(b, path))
    }

    pub(crate) fn set_bookmark(&mut self, path: &Path, on: bool) {
        let mut bookmarks = std::mem::take(&mut self.memory.bookmarks);
        bookmarks.retain(|b| !self.is_same(b, path));
        if on {
            bookmarks.push(path.to_string_lossy().into_owned());
        }
        self.memory.bookmarks = bookmarks;
        self.memory.version += 1;
        self.remember_state(BOOKMARKS, json!(self.memory.bookmarks));
    }
}

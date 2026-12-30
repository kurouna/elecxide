use std::path::{Path, PathBuf};
use std::time::SystemTime;

use text::{Change, ChangeLog, LineEnding, Text, normalize_newlines};

use crate::language::Language;
use crate::undo::{History, SavePoint};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BufferId(pub u32);

/// 読んだとき、または書いたときのファイルの状態。外で書き換えられたかを見分ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStamp {
    pub modified: Option<SystemTime>,
    pub len: u64,
}

/// 本文と、その履歴とファイルの情報。カーソルは持たない (`View` が持つ)。
///
/// 本文の編集は `Doc` を通す。ここには履歴に残さない入れ替え (`reset`) だけを公開する。
#[derive(Debug)]
pub struct Buffer {
    pub name: String,
    pub path: Option<PathBuf>,
    /// 保存に使う文字コードの名前。
    pub encoding: String,
    pub line_ending: LineEnding,
    pub language: &'static Language,
    pub read_only: bool,
    pub stamp: Option<FileStamp>,
    /// 最後に見ていたビューのカーソル。別のペインで開いたときの初期位置。
    pub last_point: usize,
    text: Text,
    log: ChangeLog,
    pub(crate) history: History,
}

impl Buffer {
    /// 改行は LF にそろえる。改行が無ければ `default_ending`。
    pub fn new(
        name: impl Into<String>,
        content: String,
        default_ending: LineEnding,
        max_undo: usize,
    ) -> Self {
        Self {
            name: name.into(),
            path: None,
            encoding: "utf-8".into(),
            line_ending: LineEnding::detect(&content).unwrap_or(default_ending),
            language: Language::plain(),
            read_only: false,
            stamp: None,
            last_point: 0,
            text: normalize_newlines(content).into(),
            log: ChangeLog::default(),
            history: History::new(max_undo),
        }
    }

    pub fn set_path(&mut self, path: PathBuf) {
        self.name =
            path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        self.language = Language::of_path(&path);
        self.path = Some(path);
    }

    pub fn dir(&self) -> Option<&Path> {
        self.path.as_deref()?.parent()
    }

    pub fn text(&self) -> &Text {
        &self.text
    }

    pub fn log(&self) -> &ChangeLog {
        &self.log
    }

    /// `*scratch*` のような編集器自身のバッファは、変更しても保存を求めない。
    pub fn is_special(&self) -> bool {
        self.name.starts_with('*')
    }

    pub fn is_modified(&self) -> bool {
        !self.is_special() && self.history.is_modified()
    }

    /// 今の版。書き始める直前に取る。
    pub fn save_point(&mut self) -> SavePoint {
        self.history.save_point()
    }

    /// `at` の版を保存済みにする。その後の編集は未保存のまま残る。
    pub fn mark_saved(&mut self, at: SavePoint) {
        self.history.mark_saved(at);
    }

    pub fn undo_steps(&self) -> usize {
        self.history.len()
    }

    /// 本文を丸ごと入れ替え、履歴を捨てる (読み直し)。読み取り専用でも効く。
    pub fn reset(&mut self, content: String, max_undo: usize) {
        self.line_ending = LineEnding::detect(&content).unwrap_or(self.line_ending);
        self.text = normalize_newlines(content).into();
        self.log.reset();
        self.history = History::new(max_undo);
        self.last_point = 0;
    }

    /// 本文を変えるただ 1 つの入口。必ず変更の記録を残す。
    pub(crate) fn apply(&mut self, range: std::ops::Range<usize>, with: &str) -> Change {
        let start_at = self.text.line_col(range.start);
        let old_end_at = self.text.line_col(range.end);
        self.text.replace(range.clone(), with);
        let change = Change {
            start: range.start,
            old_len: range.len(),
            new_len: with.len(),
            start_at,
            old_end_at,
            new_end_at: self.text.line_col(range.start + with.len()),
        };
        self.log.push(change);
        change
    }
}

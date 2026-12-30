//! `Editor` に入るものと、`Editor` から出るもの。

use std::ops::Range;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;
use text::{LineEnding, Text};

use crate::display::face::Face;
use crate::extension::{Edits, Invocation};
use crate::input::key::Chord;
use crate::model::buffer::{BufferId, FileStamp};
use crate::window::layout::WindowId;

#[derive(Clone, Debug)]
pub enum Input {
    Key(Chord),
    /// 確定した文字。キーボードからも IME からもここへ来る。
    Text(String),
    /// 変換中の文字。空なら変換は終わり。
    Preedit(Preedit),
    /// 本文を置ける広さ (ピクセル) と 1 行の高さ。
    Resize {
        width: f32,
        height: f32,
        line_height: f32,
    },
    Click {
        window: WindowId,
        /// ペインの並びと同じ座標。ペインの外なら、いちばん近い段の位置になる。
        x: f32,
        y: f32,
        extend: bool,
        clicks: usize,
    },
    /// 押したまま動かした。
    Drag {
        window: WindowId,
        x: f32,
        y: f32,
    },
    /// 段の数 (端数あり)。正なら下へ。カーソルは動かさない。
    Scroll {
        window: WindowId,
        rows: f64,
    },
    /// スクロールバーのつまみ。0 が先頭、1 が末尾。
    ScrollTo {
        window: WindowId,
        progress: f64,
    },
    Host(HostEvent),
}

/// 変換中の表示。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preedit {
    pub text: String,
    /// 変換の対象になっている文節。
    pub target: Option<Range<usize>>,
    /// エンジンが自分で出す候補 (OS の IME は OS が出すので空)。
    pub candidates: Vec<String>,
    pub selected: Option<usize>,
}

/// 使ったか。使わなければ、UI は文字の入力として続ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Handled {
    Yes,
    No,
}

/// 要求の番号。返事に付けて返す。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Request(pub u64);

#[derive(Clone, Debug)]
pub enum Effect {
    Open {
        request: Request,
        path: PathBuf,
    },
    Save(Request, SaveRequest),
    /// ファイルの名前を変える。`to` がフォルダなら、その中へ同じ名前で移す。
    Rename {
        request: Request,
        from: PathBuf,
        to: PathBuf,
    },
    List {
        request: Request,
        dir: PathBuf,
    },
    /// 拡張のコマンドを実行する。編集は `HostEvent::Edits` で返す。
    Invoke(Invocation),
    /// 設定を変えた。次回も使うように書き残す。
    Remember {
        key: &'static str,
        value: Value,
    },
    ToggleInputMethod,
    /// `after` だけ経ったら `HostEvent::Elapsed` を返す。
    Timer {
        request: Request,
        after: Duration,
    },
    Quit,
}

#[derive(Clone, Debug)]
pub struct SaveRequest {
    pub path: PathBuf,
    pub text: Text,
    pub encoding: String,
    pub line_ending: LineEnding,
    /// ディスクがこの状態から変わっていたら書かない。
    pub guard: SaveGuard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveGuard {
    /// 最後に読み書きしたときのまま。
    Unchanged(FileStamp),
    /// まだ無い。
    Absent,
    /// 何があっても書く (確かめた後)。
    Overwrite,
}

#[derive(Clone, Debug)]
pub struct LoadedFile {
    pub content: String,
    pub encoding: String,
    pub stamp: FileStamp,
    /// 保存すると元のバイト列に戻らない読み方をした。
    pub lossy: bool,
    /// ファイルに書き込めない。
    pub read_only: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenError {
    NotFound,
    IsDirectory,
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    /// ディスク側が変わっている、または無いはずのファイルがある。
    Conflict,
    /// この文字コードで書けない文字。
    Unencodable(Vec<char>),
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedFile {
    pub stamp: FileStamp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renamed {
    pub path: PathBuf,
    /// ディスクのファイルを動かした。まだ無いファイルなら、行き先だけが変わる。
    pub moved: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
}

#[derive(Clone, Debug)]
pub enum HostEvent {
    Opened(Request, Result<LoadedFile, OpenError>),
    Saved(Request, Result<SavedFile, SaveError>),
    Renamed(Request, Result<Renamed, String>),
    Listed(Request, Vec<DirEntry>),
    /// `seq` の版での色。前の色と入れ替える。
    Highlighted {
        buffer: BufferId,
        seq: u64,
        /// 色を調べた言語。別の名前で保存して言語が変わっていれば、使わない。
        language: &'static str,
        spans: Vec<(Range<usize>, Face)>,
    },
    /// `Effect::Timer` の時間が来た。
    Elapsed(Request),
    /// 拡張や AI エージェントからの編集。
    Edits(Edits),
    Message(String),
    CloseRequested,
}

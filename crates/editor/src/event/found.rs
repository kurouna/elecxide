//! 返事の中身。ファイル、検索、フォルダについて分かったこと。

use std::ops::Range;
use std::path::PathBuf;

use style::Face;

use crate::model::buffer::FileStamp;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileList {
    pub root: PathBuf,
    /// `/` 区切りの、`root` からのパス。
    pub files: Vec<String>,
    /// 上限で止めた。
    pub is_cut: bool,
}

/// 2 つのフォルダを比べた結果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderComparison {
    /// `/` 区切りのパスの順。
    pub files: Vec<(String, Likeness)>,
    /// 上限で止めた。
    pub is_cut: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Likeness {
    Same,
    Differs,
    /// 片方だけにある。
    OnlyOld,
    OnlyNew,
    /// 読めなかった。
    Unknown,
}

/// 1 つのファイルの一致。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMatches {
    pub path: PathBuf,
    /// 探したフォルダからのパス。
    pub name: String,
    pub encoding: String,
    pub lines: Vec<MatchedLine>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchedLine {
    /// 0 から始まる番号。
    pub line: usize,
    pub text: String,
    /// `text` は行の頭だけ。
    pub is_cut: bool,
    /// 行の中の一致。1 つ以上ある。
    pub found: Vec<Range<usize>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchSummary {
    pub end: SearchEnd,
    pub matches: usize,
    /// 一致のあったファイル。
    pub files: usize,
    pub binary: usize,
    pub too_large: usize,
    pub unreadable: usize,
    /// たどらなかったリンク。
    pub links: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SearchEnd {
    #[default]
    Finished,
    /// 一致が上限に達した。
    Limit,
    Killed,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct LoadedFile<T = String> {
    pub content: T,
    pub encoding: String,
    pub stamp: FileStamp,
    /// 保存すると元のバイト列に戻らない読み方をした。
    pub lossy: bool,
    /// ファイルに書き込めない。
    pub read_only: bool,
}

impl<T> LoadedFile<T> {
    pub fn map<U>(self, with: impl FnOnce(T) -> U) -> LoadedFile<U> {
        let Self { content, encoding, stamp, lossy, read_only } = self;
        LoadedFile { content: with(content), encoding, stamp, lossy, read_only }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileState {
    Present(FileStamp),
    Folder,
    Missing,
    /// 見られなかった。
    Unknown,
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

/// フォルダの属するまとまり。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Project {
    /// git の作業ツリーのいちばん上。無ければ、尋ねたフォルダ。
    pub root: PathBuf,
    /// `HEAD` のあるフォルダ。
    pub git_dir: Option<PathBuf>,
    pub head: Option<git::Head>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
}

/// 本文の見出し。並びは前から順で、深いものは、すぐ前の浅いものの中にある。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    /// 種類を表す短い語。
    pub kind: &'static str,
    pub face: Face,
    pub start: usize,
    /// 0 から始まる深さ。
    pub depth: usize,
}

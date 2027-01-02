//! 裏の仕事からの返事。

use std::path::PathBuf;
use std::sync::Arc;

use compare::Comparison;
use document::{Drawings, Sheet};
use shell::Ran;

use crate::event::{
    DirEntry, FileList, FileMatches, FileState, FolderComparison, LoadedFile, OpenError, Project,
    SearchSummary,
};
use crate::model::revision::Revision;

/// 裏の仕事の結果。何度かに分けて届くことがある。
#[derive(Clone, Debug)]
pub enum Reply {
    /// `Task::ListDir` の返事。
    Entries(Vec<DirEntry>),
    /// `Task::ListDir` で、使う人が選ぶまで調べないもの。
    Withheld,
    /// `Task::ListFiles` で見つけた分。
    Files(FileList),
    /// `Task::Grep` で見つけた分。
    Matches(Vec<FileMatches>),
    /// `Task::Grep` のまとめ。
    Searched(SearchSummary),
    /// `Task::Project` の返事。
    Project(Project),
    /// `Task::Stat` の返事。頼んだ順。
    States(Vec<FileState>),
    /// `Task::Create`、`Task::Trash`、`Task::BrowseFile`、`Task::Reveal`、`Task::Print` の返事。手を付けたパスか、できなかった理由。
    Done(Result<PathBuf, String>),
    /// 標準出力か、1 行で伝える失敗の理由。
    Git(Result<String, String>),
    /// `Task::Lexicon` の返事。
    Lexicon(Result<Box<lexicon::Answer>, String>),
    /// `Task::Load` の返事。
    Loaded(Result<LoadedFile, OpenError>),
    /// `Editor::write` か `Task::ExportPdf` で書いた結果。
    Saved(Result<crate::event::SavedFile, crate::event::SaveError>),
    /// `Task::Reload` の返事。
    Reloaded(Result<LoadedFile<Box<Revision>>, OpenError>),
    /// `Task::Compare` の返事。途中でやめたか、できなかったなら、その理由。
    Compared(Result<Comparison, String>),
    /// `Task::CompareFolders` の返事。
    Folders(Result<FolderComparison, String>),
    /// `Task::Typeset` の返事。図を描く間は、描いていないままの途中の返事が 1 つ先に届く。
    Typeset { sheet: Box<Sheet>, drawings: Arc<Drawings> },
    /// `Task::Run` の返事。動かせなければ、その理由。
    Ran(Result<Ran, String>),
    /// `Task::Shell` の、届いた分の出力。
    Said(String),
    /// `Task::Agent` で、エージェントの側に起きたこと。`Task::AgentPast` で見つかった会話も。
    Agent(Vec<agent::Event>),
    /// `Task::Translator` で、翻訳に起きたこと。
    Translation(Vec<translate::Report>),
    /// `Order::Candidates` の答え。頼んだ読みと、その文節。
    Candidates(String, Vec<migemo::Segment>),
    /// `Task::Shell`、`Task::Agent`、`Task::AgentPast`、`Task::Translator`、`Task::Candidates` が終わった。始められなければ、その理由。頼まずに終わったエージェントも。
    Ended(Result<(), String>),
    /// `Task::Plugin` の返事。
    Plugin(plugin::Answer),
    /// `Effect::Choose` で選んだファイル。選ばずに閉じたら `None`。画面を出せなければ、その理由。
    Chosen(Result<Option<PathBuf>, String>),
    /// `Effect::Timer` の時間が来た。
    Elapsed,
}

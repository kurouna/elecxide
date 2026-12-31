//! `Editor` に入るものと、`Editor` から出るもの。

use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use agent::Talk;
use compare::{Comparison, Options};
use document::{Drawings, Format, Ink, Sheet};
use git::Operation;
use serde_json::Value;
use shell::Ran;
use style::Face;
use text::{LineEnding, Pattern, Text};

use crate::extension::Edits;
use crate::input::key::Chord;
use crate::model::buffer::{BufferId, FileStamp};
use crate::model::revision::{Basis, Revision};
use crate::window::layout::WindowId;
use crate::window::windows::BorderId;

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
    /// 押したまま動かした。ペインの外に出ていれば、`Release` まで、止めていても画面が動き続ける。
    Drag {
        window: WindowId,
        x: f32,
        y: f32,
    },
    /// 選択を引いていたボタンを離した。
    Release,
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
    /// 画面の押せる所。ペインの中のものなら、先にそのペインを選ぶ。
    Press {
        window: Option<WindowId>,
        action: Action,
    },
    /// タブを `to` 番目へ動かす。
    MoveTab {
        buffer: BufferId,
        to: usize,
    },
    /// 境目を `at` (ペインの並びと同じ座標) へ引く。`is_done` は、離したとき。
    DragBorder {
        border: BorderId,
        at: f32,
        is_done: bool,
    },
    /// 境目を標準の所に戻す。
    ResetBorder {
        border: BorderId,
    },
    /// 外からファイルを落とした。
    Drop {
        window: Option<WindowId>,
        paths: Vec<PathBuf>,
    },
    Host(HostEvent),
}

/// 押すと起きること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Command(&'static str),
    Show(BufferId),
    Close(BufferId),
    /// 押したペインの、本文のこの位置にあるリンクを開く。
    Follow(usize),
    /// 押したペインの、この番号の行の全体を見せる。
    Expand(usize),
    /// 押したペインの、この番号のコードを写す。
    CopyCode(usize),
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

impl Preedit {
    /// 文節の範囲を、文字の切れ目に載せる。外から届くので、文字の途中や外を指すことがある。
    pub(crate) fn checked(mut self) -> Self {
        let text = &self.text;
        let on_text = |t: Range<usize>| text.floor_char_boundary(t.start)..text.floor_char_boundary(t.end);
        self.target =
            self.target.take().filter(|t| t.end <= text.len()).map(on_text).filter(|t| t.start < t.end);
        self
    }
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
    /// 時間の掛かる仕事を始める。
    Start(Request, Task),
    /// 始めた仕事をやめる。終わっていれば何も起こらない。
    Cancel(Request),
    /// 動いている仕事に伝える。終わっていれば何も起こらない。
    Tell(Request, Order),
    /// `HostEvent::Edits` を加えたか。断ったなら、その理由。
    Edited(Request, Result<(), String>),
    /// 次回も使うように書き残す。
    Remember {
        store: Store,
        key: &'static str,
        value: Value,
    },
    /// 日本語入力を切り替える。
    ToggleInputMethod,
    /// 文字を変換し直す。自前の変換エンジンが、変換中の文字を `Input::Preedit` で返す。できなければ、空のものを返す。
    Reconvert(String),
    /// 確定したばかりのこの文字を、変換中に戻す。返事は `Reconvert` と同じ。
    UndoCommit(String),
    /// 変換エンジンを起動し直す。
    RestartInputMethod,
    /// ユーザー辞書が変わった。変換エンジンを使っていれば、黙って読み直させる。
    ReloadInputMethod,
    /// OS の画面で、使う人にファイルを選んでもらう。閉じたら `Reply::Chosen` を返す。
    Choose(Request, FileDialog),
    /// `after` だけ経ったら `Reply::Elapsed` を返す。
    Timer {
        request: Request,
        after: Duration,
    },
    /// これらのフォルダだけを見張る。前に頼んだ分は、もう見張らなくてよい。
    Watch(Vec<PathBuf>),
    /// OS の標準のブラウザなどで開く。
    Browse(String),
    Quit,
}

/// OS の画面で選んでもらうもの。どちらも `dir` を見せるところから始める。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileDialog {
    /// 開くファイル。
    Open { dir: PathBuf },
    /// 保存する先。もうあるファイルなら、上書きしてよいかも画面が尋ねる。
    Save { dir: PathBuf, name: String },
}

/// 動いている仕事に伝えること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    /// 打った行。改行は付けない。
    Line(String),
    /// `Ctrl+C`。
    Interrupt,
    /// エージェントへの頼み。
    Agent(agent::Order),
    /// 翻訳の頼み。
    Translation(translate::Order),
    /// この読みの候補。ローマ字か、ひらがな。前に頼んだものは、もう要らない。
    Candidates(String),
}

/// シェルに 1 度だけ読ませる行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRequest {
    pub line: String,
    pub dir: PathBuf,
    /// 標準入力に送る文字。
    pub input: Option<String>,
    /// 待つ時間。
    pub seconds: usize,
    /// 名前だけで呼んだプログラムを、`dir` からは探さない。
    pub is_from_path: bool,
}

/// 裏で行う仕事。
#[derive(Clone, Debug)]
pub enum Task {
    /// 1 度だけ動かし、終わるのを待つ。
    Run(RunRequest),
    /// 対話するシェル。`Effect::Tell` で打った行を送る。
    Shell {
        dir: PathBuf,
    },
    /// フォルダの中身を 1 段だけ並べる。
    ListDir {
        dir: PathBuf,
    },
    /// `dir` を含むプロジェクトのファイルを並べる。
    ListFiles {
        dir: PathBuf,
    },
    /// `dir` の属するプロジェクトを調べる。
    Project {
        dir: PathBuf,
    },
    Grep(GrepQuery),
    /// 空のファイルかフォルダを作る。もうあれば断る。
    Create {
        path: PathBuf,
        is_dir: bool,
    },
    /// ごみ箱に入れる。
    Trash(PathBuf),
    /// HTML のファイルを、標準のブラウザで開く。`Effect::Browse` は、`.html` に決めたプログラムで開いてしまう。
    BrowseFile(PathBuf),
    /// OS のファイルの一覧で見せる。
    Reveal(PathBuf),
    /// git を動かす。`root` は作業ツリーのいちばん上。
    Git {
        root: PathBuf,
        /// 使う人が信頼した保管庫か。書き込む操作は、そうでなければ断られる。
        is_trusted: bool,
        operation: Operation,
    },
    /// ファイルの今の様子を見る。
    Stat(Vec<PathBuf>),
    /// 裏で読む。使う人が待つなら `Effect::Open`。
    Load {
        path: PathBuf,
    },
    /// 開いているファイルを読み直し、`basis` をその内容にする編集まで求める。
    Reload {
        path: PathBuf,
        basis: Basis,
    },
    /// 2 つの本文を比べる。
    Compare {
        old: Text,
        new: Text,
        options: Options,
    },
    /// 2 つのフォルダの、すべてのファイルを比べる。
    CompareFolders {
        old: PathBuf,
        new: PathBuf,
    },
    /// エージェントを起こし、`Effect::Tell` で頼みを伝える。
    Agent {
        connection: agent::Connection,
        dir: PathBuf,
    },
    /// 翻訳のエンジンを受け持つ。`Effect::Tell` で頼みを伝える。しばらく使わなければ、自分で終わる。
    Translator,
    /// 書式を読み、見せる行に並べる。
    Typeset {
        manuscript: Manuscript,
        ink: Ink,
        /// 本文の画像を探し始めるフォルダ。
        dir: Option<PathBuf>,
        /// 前に作った絵。
        drawings: Arc<Drawings>,
    },
    /// プラグインを読むか、動かす。
    Plugin(plugin::Order),
    /// 検索のために、変換の候補を引く。しばらく使わなければ、自分で終わる。
    Candidates {
        helper: PathBuf,
        /// 辞書のあるフォルダ。書き込まない。
        profile: PathBuf,
        /// 辞書の写しを置くフォルダ。
        home: PathBuf,
    },
    /// Mozc のユーザー辞書を読むか、書き換える。`profile` は Mozc の学習のあるフォルダ。
    Lexicon {
        profile: PathBuf,
        order: lexicon::Order,
    },
}

impl Task {
    /// 仕事が途中で落ちたときの、最後の返事。受け手がいつも待っている形で返すので、待ち続けも、頼み直し続けもしない。
    pub fn broken(&self, reason: String) -> Reply {
        match self {
            Self::Run(_) => Reply::Ran(Err(reason)),
            Self::Shell { .. }
            | Self::Agent { .. }
            | Self::Translator
            | Self::Candidates { .. }
            | Self::Plugin(_) => Reply::Ended(Err(reason)),
            Self::ListDir { .. } => Reply::Entries(Vec::new()),
            Self::ListFiles { dir } => {
                Reply::Files(FileList { root: dir.clone(), files: Vec::new(), is_cut: true })
            }
            Self::Project { dir } => Reply::Project(Project { root: dir.clone(), ..Project::default() }),
            Self::Grep(_) => {
                Reply::Searched(SearchSummary { end: SearchEnd::Failed(reason), ..SearchSummary::default() })
            }
            Self::Create { .. } | Self::Trash(_) | Self::BrowseFile(_) | Self::Reveal(_) => {
                Reply::Done(Err(reason))
            }
            Self::Git { .. } => Reply::Git(Err(reason)),
            Self::Lexicon { .. } => Reply::Lexicon(Err(reason)),
            Self::Stat(paths) => Reply::States(vec![FileState::Unknown; paths.len()]),
            Self::Load { .. } => Reply::Loaded(Err(OpenError::Other(reason))),
            Self::Reload { .. } => Reply::Reloaded(Err(OpenError::Other(reason))),
            Self::Compare { .. } => Reply::Compared(Err(reason)),
            Self::CompareFolders { .. } => Reply::Folders(Err(reason)),
            // 見せる所に、訳を見せる
            Self::Typeset { drawings, .. } => {
                Reply::Typeset { sheet: Sheet::plain(reason).into(), drawings: drawings.clone() }
            }
        }
    }
}

/// 並べる前の中身。
#[derive(Clone, Debug)]
pub enum Manuscript {
    Text(Text, Format),
    /// エージェントとの会話。
    Talk(Box<Talk>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrepQuery {
    pub pattern: String,
    /// `pattern` を正規表現ではなく、そのままの文字として探す。
    pub literal: bool,
    pub case_sensitive: bool,
    /// 調べるファイルの名前。`*.rs;*.md` の形で、空ならすべて。
    pub files: String,
    pub dir: PathBuf,
}

impl GrepQuery {
    pub fn pattern(&self) -> Result<Pattern, String> {
        if self.literal {
            return Ok(Pattern::literal(&self.pattern, self.case_sensitive));
        }
        Pattern::regexp(&self.pattern, self.case_sensitive).map_err(|e| e.to_string())
    }
}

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

/// 書き残す先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Store {
    /// 使う人が書き換えてもよい設定。
    Settings,
    /// 編集器が覚えておくこと。
    State,
}

/// 名前で実行したコマンドの結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 終えた。伝えることがあれば、その文。
    Done(Option<String>),
    /// 足りないことを尋ねている。
    Asking(String),
    /// ファイルかプラグインを待っている。
    Working,
    /// 使う人が何かの途中なので、始めなかった。後でもう一度頼めばよい。
    Busy,
    Failed(String),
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

/// 裏の仕事の結果。何度かに分けて届くことがある。
#[derive(Clone, Debug)]
pub enum Reply {
    /// `Task::ListDir` の返事。
    Entries(Vec<DirEntry>),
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
    /// `Task::Create`、`Task::Trash`、`Task::BrowseFile`、`Task::Reveal` の返事。手を付けたパスか、できなかった理由。
    Done(Result<PathBuf, String>),
    /// 標準出力か、1 行で伝える失敗の理由。
    Git(Result<String, String>),
    /// `Task::Lexicon` の返事。
    Lexicon(Result<Box<lexicon::Answer>, String>),
    /// `Task::Load` の返事。
    Loaded(Result<LoadedFile, OpenError>),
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
    /// `Task::Agent` で、エージェントの側に起きたこと。
    Agent(Vec<agent::Event>),
    /// `Task::Translator` で、翻訳に起きたこと。
    Translation(Vec<translate::Report>),
    /// `Order::Candidates` の答え。頼んだ読みと、その文節。
    Candidates(String, Vec<migemo::Segment>),
    /// `Task::Shell`、`Task::Agent`、`Task::Translator`、`Task::Candidates` が終わった。始められなければ、その理由。頼まずに終わったエージェントも。
    Ended(Result<(), String>),
    /// `Task::Plugin` の返事。
    Plugin(plugin::Answer),
    /// `Effect::Choose` で選んだファイル。選ばずに閉じたら `None`。画面を出せなければ、その理由。
    Chosen(Result<Option<PathBuf>, String>),
    /// `Effect::Timer` の時間が来た。
    Elapsed,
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

#[derive(Clone, Debug)]
pub enum HostEvent {
    Opened(Request, Result<LoadedFile, OpenError>),
    Saved(Request, Result<SavedFile, SaveError>),
    Renamed(Request, Result<Renamed, String>),
    /// `seq` の版での色。前の色と入れ替える。
    Highlighted {
        buffer: BufferId,
        seq: u64,
        /// 色を調べた言語。別の名前で保存して言語が変わっていれば、使わない。
        language: &'static str,
        spans: Vec<(Range<usize>, Face)>,
    },
    /// `seq` の版での見出し。求められない本文なら `None`。
    Outlined {
        buffer: BufferId,
        seq: u64,
        symbols: Option<Vec<Symbol>>,
    },
    /// 裏の仕事からの返事。`done` なら、これが最後。
    Reply {
        request: Request,
        reply: Reply,
        done: bool,
    },
    /// 外からの編集。
    Edits(Edits),
    Message(String),
    /// 入っている書体の名前。
    Fonts(Vec<String>),
    /// 日本語入力の状態を表す文字。使えなければ `None`。
    InputMethod(Option<String>),
    /// 見張っているフォルダの中で、何かが変わった。
    Touched,
    /// ウィンドウが選ばれたか、ほかへ移ったか。
    Activated(bool),
    CloseRequested,
}

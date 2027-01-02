//! 裏で行う仕事。

use std::path::PathBuf;
use std::sync::Arc;

use agent::Talk;
use compare::Options;
use document::{Drawings, Format, Ink, Sheet};
use git::Operation;
use text::{Pattern, Text};

use crate::event::{
    FileList, FileState, OpenError, Project, Reply, RunRequest, SaveError, SaveGuard, SearchEnd,
    SearchSummary,
};
use crate::model::revision::Basis;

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
        /// 使う人が今選んだものか。そうでなければ、リンクがネットワークへ続くものは調べない。
        is_chosen: bool,
    },
    /// `dir` の中のファイルを並べる。
    ListFiles {
        dir: PathBuf,
        /// `dir` を含むプロジェクトのすべて。
        is_whole_project: bool,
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
    /// 標準のブラウザに、印刷の画面を出してもらう。
    Print(Page),
    /// PDF にして `path` へ書く。
    ExportPdf {
        page: Page,
        layout: paper::Layout,
        path: PathBuf,
        guard: SaveGuard,
    },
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
        opening: agent::Opening,
    },
    /// `dir` での過去の会話を尋ねる。`Reply::Agent` で届く。
    AgentPast {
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
    /// 止めた同じ仕事が終わってから始める。エージェント 2 つに、同じ会話の記録へ書かせない。
    pub fn is_one_at_a_time(&self) -> bool {
        matches!(self, Self::Agent { .. })
    }

    /// 仕事が途中で落ちたときの、最後の返事。受け手がいつも待っている形で返すので、待ち続けも、頼み直し続けもしない。
    pub fn broken(&self, reason: String) -> Reply {
        match self {
            Self::Run(_) => Reply::Ran(Err(reason)),
            Self::Shell { .. }
            | Self::Agent { .. }
            | Self::AgentPast { .. }
            | Self::Translator
            | Self::Candidates { .. }
            | Self::Plugin(_) => Reply::Ended(Err(reason)),
            Self::ListDir { .. } => Reply::Entries(Vec::new()),
            Self::ListFiles { dir, .. } => {
                Reply::Files(FileList { root: dir.clone(), files: Vec::new(), is_cut: true })
            }
            Self::Project { dir } => Reply::Project(Project { root: dir.clone(), ..Project::default() }),
            Self::Grep(_) => {
                Reply::Searched(SearchSummary { end: SearchEnd::Failed(reason), ..SearchSummary::default() })
            }
            Self::Create { .. } | Self::Trash(_) | Self::BrowseFile(_) | Self::Reveal(_) | Self::Print(_) => {
                Reply::Done(Err(reason))
            }
            Self::ExportPdf { .. } => Reply::Saved(Err(SaveError::Other(reason))),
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

/// 紙に出すもの。
#[derive(Clone, Debug)]
pub struct Page {
    pub manuscript: Manuscript,
    pub title: String,
    /// 本文の画像を探し始めるフォルダ。
    pub dir: Option<PathBuf>,
    /// タブの幅 (桁)。
    pub tab_width: usize,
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

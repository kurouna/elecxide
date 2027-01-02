//! `Editor` が外に頼むこと。

use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;
use text::{LineEnding, Text};

use crate::event::Task;
use crate::model::buffer::FileStamp;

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
    /// 一覧の設定に 1 つ足して書き残す。ほかのウィンドウがその間に足したものは、残す。
    Include {
        key: &'static str,
        item: Value,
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
    /// 動いたまま、ウィンドウを隠す。
    Hide,
    /// 別のアプリを使っている人に、気付いてもらう。`what` は決まった文だけ。画面を共有していることがあるので、仕事の中身は入れられない形にしてある。
    Notify {
        who: String,
        what: &'static str,
    },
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

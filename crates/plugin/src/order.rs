//! 編集器が裏に頼むことと、その返事。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::{Change, Input, Manifest, Program};

#[derive(Clone, Debug)]
pub enum Order {
    /// フォルダのプラグインをすべて読む。フォルダが無ければ、見本を入れて作る。
    Load {
        dir: PathBuf,
    },
    /// OS のファイルの一覧で見せるものを決める。
    Locate {
        dir: PathBuf,
    },
    Run {
        program: Arc<dyn Program>,
        input: Box<Input>,
        limit: Duration,
    },
}

#[derive(Clone, Debug)]
pub enum Answer {
    /// ファイルの名前の順。フォルダを読めなければ、その理由。
    Loaded(Result<Vec<Found>, String>),
    Located(Result<PathBuf, String>),
    Ran(Result<Change, String>),
}

/// 1 つのファイルを読んだ結果。
#[derive(Clone, Debug)]
pub struct Found {
    pub file: String,
    /// 使えなければ、その理由。何行かになることがある。
    pub plugin: Result<(Manifest, Arc<dyn Program>), String>,
}

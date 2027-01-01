//! grep の結果を、ファイルをまたいで置き換える途中の状態。

use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

use text::Pattern;

use crate::model::buffer::BufferId;
use crate::model::marks::Span;
use crate::model::marks::found::FoundLine;
use crate::search::replace::{Asked, Template};

/// 一致のあったファイル。
#[derive(Clone, Debug)]
pub(crate) struct Found {
    pub path: PathBuf,
    /// 探したフォルダからのパス。
    pub name: String,
    pub lines: Vec<Rc<FoundLine>>,
}

/// 置き換えの途中。
#[derive(Debug)]
pub(crate) struct Sweep {
    pub pattern: Pattern,
    pub template: Template,
    /// まだ見ていないファイル。
    pub files: VecDeque<Found>,
    /// 今のファイルと、その残りの一致。
    pub file: Option<(BufferId, String)>,
    pub hits: VecDeque<(Span, Asked)>,
    /// 今のファイルを、もう画面に出した。
    pub is_shown: bool,
    /// 残りのファイルも尋ねない。
    pub is_all: bool,
    pub replaced: usize,
    pub touched: Vec<BufferId>,
    pub changed: usize,
    pub read_only: usize,
    pub missing: usize,
    pub unreadable: usize,
}

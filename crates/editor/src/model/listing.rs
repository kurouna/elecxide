//! 作って見せるバッファ (`*Occur*` など) の、行ごとの行き先。

use std::ops::Range;
use std::path::PathBuf;

use git::Change;

use crate::model::buffer::BufferId;
use crate::model::marker::Marker;
use crate::outside::files::Spot;
use style::Face;

/// 行を選んだときに起こること。一覧の中で行を見分けるのにも使う。
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Target {
    Place {
        buffer: BufferId,
        at: Marker,
    },
    Buffer(BufferId),
    /// まだ開いていないかもしれないファイル。
    File {
        path: PathBuf,
        spot: Option<Spot>,
    },
    /// `buffer` のペインでコマンドを実行する。
    Command {
        name: &'static str,
        buffer: BufferId,
    },
    /// 本文のペインで、引数を付けてコマンドを実行する。
    Run {
        name: &'static str,
        arg: String,
    },
    /// 本文の見出し。編集で位置が変わっても見分けられるよう、上の見出しからの名前で呼ぶ。
    Symbol {
        buffer: BufferId,
        name: String,
        /// 同じ名前の何番目か。
        nth: usize,
    },
    /// 下の行を開け閉めする行。
    Folder(PathBuf),
    /// 下の行を開け閉めするだけの見出し。
    Section(&'static str),
    /// 設定の項目。`config.json` の名前で呼ぶ。
    Setting(&'static str),
    Git {
        root: PathBuf,
        item: GitItem,
    },
}

/// Git サイドバーの行。パスは `root` からの、`/` 区切りのもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum GitItem {
    /// 今のブランチの行。
    Repository,
    Changes,
    History,
    Commit(String),
    File {
        /// 無ければ、まだ記録していない変更。
        commit: Option<String>,
        path: String,
        change: Change,
        /// 名前を変える前のもの。
        from: Option<String>,
    },
}

/// 項目。
#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub target: Target,
    /// 使わない一覧が多く、行の数も多いので、使うときだけ持つ。
    more: Option<Box<More>>,
}

/// 木や表の形をした一覧の項目が、ほかに持つもの。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct More {
    /// 0 から始まる深さ。
    pub depth: usize,
    /// 下に行を持てる行なら、開いているか。
    pub is_open: Option<bool>,
    /// 段の右端に寄せて出す文字。
    pub tail: Option<(String, Face)>,
    /// 選んでいる間、エコー行に出す説明。
    pub hint: String,
}

impl Item {
    pub fn depth(&self) -> usize {
        self.more.as_ref().map_or(0, |m| m.depth)
    }

    /// 下に行を持てる行なら、開いているか。
    pub fn is_open(&self) -> Option<bool> {
        self.more.as_ref()?.is_open
    }

    /// 行の中の、開け閉めの印の終わり。印が無ければ 0。
    pub fn mark_end(&self) -> usize {
        self.is_open().map_or(0, |_| INDENT.len() * self.depth() + OPEN.len())
    }

    pub fn tail(&self) -> Option<&(String, Face)> {
        self.more.as_ref()?.tail.as_ref()
    }

    pub fn hint(&self) -> Option<&str> {
        self.more.as_ref().map(|m| m.hint.as_str()).filter(|h| !h.is_empty())
    }
}

/// 深さ 1 つ分の字下げと、開け閉めの印。幅はどれも同じにして、名前をそろえる。
const INDENT: &str = "  ";
const OPEN: &str = "▾ ";
const CLOSED: &str = "▸ ";
const LEAF: &str = "  ";

#[derive(Debug)]
pub(crate) struct Listing {
    /// `next-error` で順に訪ねるもの。
    pub is_results: bool,
    /// 行き先のある行と、その行き先。上から順。
    items: Vec<(usize, Item)>,
    /// 最後に訪ねた項目。
    pub current: Option<usize>,
}

impl Listing {
    /// `line` の行から続く項目を足す。
    pub fn extend(&mut self, line: usize, page: Page) {
        self.items.extend(page.items.into_iter().map(|(l, item)| (line + l, item)));
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn get(&self, index: usize) -> Option<(usize, &Target)> {
        self.item(index).map(|(line, item)| (line, &item.target))
    }

    pub fn item(&self, index: usize) -> Option<(usize, &Item)> {
        self.items.get(index).map(|(line, item)| (*line, item))
    }

    /// 1 つ上の深さの項目。
    pub fn parent_of(&self, index: usize) -> Option<usize> {
        let depth = self.item(index)?.1.depth();
        (0..index).rev().find(|i| self.items[*i].1.depth() < depth)
    }

    /// その行の項目。無ければ、次の項目を `Err` で返す。
    pub fn near(&self, line: usize) -> Result<usize, usize> {
        self.items.binary_search_by_key(&line, |(l, _)| *l)
    }

    pub fn at_line(&self, line: usize) -> Option<usize> {
        self.near(line).ok()
    }

    /// 同じ行き先の行。
    pub fn line_of(&self, target: &Target) -> Option<usize> {
        self.items.iter().find(|(_, item)| item.target == *target).map(|(line, _)| *line)
    }

    /// 今の行を示すための、最後に訪ねた行。
    pub fn current_line(&self) -> Option<usize> {
        self.get(self.current?).map(|(line, _)| line)
    }
}

/// 組み立て中の一覧。
#[derive(Debug, Default)]
pub(crate) struct Page {
    pub text: String,
    pub spans: Vec<(Range<usize>, Face)>,
    lines: usize,
    items: Vec<(usize, Item)>,
    is_results: bool,
}

impl Page {
    /// 次に足す項目の番号。
    pub fn next_index(&self) -> usize {
        self.items.len()
    }

    /// `next-error` で順に訪ねる一覧。
    pub fn results() -> Self {
        Self { is_results: true, ..Self::default() }
    }

    /// 1 行足す。`spans` は行の中の位置。
    pub fn line(
        &mut self,
        line: &str,
        spans: impl IntoIterator<Item = (Range<usize>, Face)>,
        target: Option<Target>,
    ) {
        if self.lines > 0 {
            self.text.push('\n');
        }
        let start = self.text.len();
        self.spans.extend(spans.into_iter().map(|(r, face)| (start + r.start..start + r.end, face)));
        self.items.extend(target.map(|target| (self.lines, Item { target, more: None })));
        self.text.push_str(line);
        self.lines += 1;
    }

    /// 木の 1 行を足す。字下げと印は `more` から作る。
    pub fn node(
        &mut self,
        name: &str,
        spans: impl IntoIterator<Item = (Range<usize>, Face)>,
        target: Target,
        more: More,
    ) {
        let mark = more.is_open.map_or(LEAF, |open| if open { OPEN } else { CLOSED });
        let before = INDENT.repeat(more.depth) + mark;
        let start = before.len();
        let spans = spans.into_iter().map(|(r, face)| (start + r.start..start + r.end, face));
        let mark = [(0..start, Face::Comment)];
        self.line(&(before + name), mark.into_iter().chain(spans), Some(target));
        if let Some((_, item)) = self.items.last_mut() {
            item.more = Some(Box::new(more));
        }
    }

    /// 1 行も無ければ、そのことを書く。
    pub fn or_note(mut self, note: &str) -> Self {
        if self.is_empty() {
            self.line(note, [(0..note.len(), Face::Comment)], None);
        }
        self
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// 1 行も無い。
    pub fn is_empty(&self) -> bool {
        self.lines == 0
    }

    pub fn finish(self) -> (String, Vec<(Range<usize>, Face)>, Listing) {
        (self.text, self.spans, Listing { is_results: self.is_results, items: self.items, current: None })
    }
}

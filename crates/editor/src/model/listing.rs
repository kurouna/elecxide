//! 作って見せるバッファ (`*Occur*` など) の、行ごとの行き先。

use std::any::Any;
use std::fmt::Debug;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use crate::command::{CommandResult, Context};
use crate::model::buffer::BufferId;
use crate::model::file_kind::FileKind;
use crate::model::marks::Marker;
use crate::model::marks::found::FoundLine;
use style::Face;

/// バッファの中の行き先。
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Spot {
    At(Marker),
    /// 行と、行の中のバイト。どちらも 0 から。
    Line(usize, Range<usize>),
    /// 並べたときの行と、行の中のバイト。後で上の行が増減していても、同じ行を近くから探す。
    Found(Rc<FoundLine>, Range<usize>),
}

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
    /// 一覧を作った機能だけが中身を知るもの。
    Own(Own),
}

/// 1 つの機能だけが中身を知るもの。一覧とサイドバーに並べるか、コマンドが何についてのものかとして持ち運ぶ。
pub(crate) trait Thing: Debug + PartialEq + 'static {
    /// 一覧で選んだときにすること。`stay` なら、見せるだけで一覧に残る。
    fn choose(&self, _c: &mut Context<'_>, _stay: bool) -> CommandResult {
        Err("Nothing to choose".into())
    }

    /// ディスクの上のものなら、そのパス。
    fn path(&self) -> Option<PathBuf> {
        None
    }
}

trait AnyThing: Any + Debug {
    fn choose(&self, c: &mut Context<'_>, stay: bool) -> CommandResult;
    fn path(&self) -> Option<PathBuf>;
    fn is_same(&self, other: &dyn AnyThing) -> bool;
}

impl<T: Thing> AnyThing for T {
    fn choose(&self, c: &mut Context<'_>, stay: bool) -> CommandResult {
        Thing::choose(self, c, stay)
    }

    fn path(&self) -> Option<PathBuf> {
        Thing::path(self)
    }

    fn is_same(&self, other: &dyn AnyThing) -> bool {
        (other as &dyn Any).downcast_ref() == Some(self)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Own(Rc<dyn AnyThing>);

impl PartialEq for Own {
    fn eq(&self, other: &Self) -> bool {
        self.0.is_same(&*other.0)
    }
}

impl Own {
    pub fn choose(&self, c: &mut Context<'_>, stay: bool) -> CommandResult {
        self.0.choose(c, stay)
    }
}

impl Target {
    pub fn own(thing: impl Thing) -> Self {
        Self::Own(Own(Rc::new(thing)))
    }

    /// 機能の並べたもの。ほかの機能のものなら無い。
    pub fn get<T: Thing>(&self) -> Option<&T> {
        let Self::Own(Own(thing)) = self else { return None };
        (&**thing as &dyn Any).downcast_ref()
    }

    /// 1 つのバッファについてのものなら、そのバッファ。
    pub fn buffer(&self) -> Option<BufferId> {
        match self {
            Self::Place { buffer, .. }
            | Self::Buffer(buffer)
            | Self::Command { buffer, .. }
            | Self::Symbol { buffer, .. } => Some(*buffer),
            Self::File { .. } | Self::Run { .. } | Self::Folder(_) | Self::Section(_) | Self::Own(_) => None,
        }
    }

    /// ディスクの上のものなら、そのパス。
    pub fn path(&self) -> Option<PathBuf> {
        match self {
            Self::File { path, .. } | Self::Folder(path) => Some(path.clone()),
            Self::Own(Own(thing)) => thing.path(),
            _ => None,
        }
    }
}

/// 項目。
#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub target: Target,
    /// 使わない一覧が多く、行の数も多いので、使うときだけ持つ。
    more: Option<Box<More>>,
}

/// 項目の役割。どう見せるかは、描く側が決める。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    Plain,
    /// 下の項目をまとめる見出し。
    Heading,
    /// 名前で始まる、ファイルの行。
    File(FileKind),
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
    /// `tail` は件数。
    pub is_count: bool,
    pub role: Role,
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

    pub fn role(&self) -> Role {
        self.more.as_ref().map_or(Role::Plain, |m| m.role)
    }

    /// 右端に寄せた文字は、件数か。
    pub fn has_count(&self) -> bool {
        self.more.as_ref().is_some_and(|m| m.is_count && m.tail.is_some())
    }

    pub fn hint(&self) -> Option<&str> {
        self.more.as_ref().map(|m| m.hint.as_str()).filter(|h| !h.is_empty())
    }
}

/// 深さ 1 つ分の字下げと、開け閉めの印。幅はどれも同じにして、名前をそろえる。
pub(crate) const INDENT: &str = "  ";
const OPEN: &str = "▾ ";
/// 開いている印の、空白を除いた字。
pub const OPEN_MARK: &str = OPEN.split_at(OPEN.len() - 1).0;
const CLOSED: &str = "▸ ";
pub(crate) const LEAF: &str = "  ";

#[derive(Debug)]
pub(crate) struct Listing {
    /// `next-error` で順に訪ねるもの。
    pub is_results: bool,
    /// 行き先のある行と、その行き先。上から順。
    items: Vec<(usize, Item)>,
    /// 行き先の無い説明の行と、その深さ。上から順。
    notes: Vec<(usize, usize)>,
    /// 最後に訪ねた項目。
    pub current: Option<usize>,
}

impl Listing {
    /// `line` の行から続く項目を足す。
    pub fn extend(&mut self, line: usize, page: Page) {
        self.items.extend(page.items.into_iter().map(|(l, item)| (line + l, item)));
        self.notes.extend(page.notes.into_iter().map(|(l, depth)| (line + l, depth)));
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

    /// その行の項目。
    pub fn on_line(&self, line: usize) -> Option<&Item> {
        Some(self.item(self.at_line(line)?)?.1)
    }

    /// 行の深さ。項目でない行にもある。
    pub fn depth_at(&self, line: usize) -> usize {
        let note = || self.notes.binary_search_by_key(&line, |(l, _)| *l).map_or(0, |i| self.notes[i].1);
        self.on_line(line).map_or_else(note, Item::depth)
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
    notes: Vec<(usize, usize)>,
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

    /// 1 行足す。`spans` は行の中の位置。ファイルの名前に改行があっても、後ろの行を崩さないよう、空白で見せる。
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
        self.text += &line.replace(['\n', '\r'], " ");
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

    /// 行き先の無い、説明の 1 行を足す。
    pub fn note(&mut self, text: &str, depth: usize) {
        self.notes.push((self.lines, depth));
        self.line(text, [(0..text.len(), Face::Comment)], None);
    }

    /// 1 行も無ければ、そのことを書く。
    pub fn or_note(mut self, note: &str) -> Self {
        if self.is_empty() {
            self.note(note, 0);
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
        (
            self.text,
            self.spans,
            Listing { is_results: self.is_results, items: self.items, notes: self.notes, current: None },
        )
    }
}

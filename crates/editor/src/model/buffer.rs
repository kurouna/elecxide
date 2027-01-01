use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use document::{Form, Sheet};
use text::{Bias, ChangeLog, LineEnding, Patch, Text, normalize_newlines};

use constants::files::UTF8;

use crate::environment::paths;
use crate::model::language::Language;
use crate::model::layer::Layer;
use crate::model::listing::{Listing, Page};
use crate::model::marks::highlight::Highlights;
use crate::model::marks::{Marker, Markers, Span};
use crate::model::revision::{Basis, Revision};
use crate::model::undo::{EditKind, History, Moment, Version};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BufferId(pub u32);

/// 読んだとき、または書いたときのファイルの状態。外で書き換えられたかを見分ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStamp {
    pub modified: Option<SystemTime>,
    pub len: u64,
}

/// 読んだか書いた後の、ディスクの上のファイルの様子。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outside {
    #[default]
    Same,
    /// 外で書き換えられ、まだ取り込んでいない。
    Changed,
    /// 消されたか、名前を変えられた。
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BufferKind {
    /// ファイルの内容。まだファイルの無いものも含む。
    File,
    /// `*scratch*`。変更しても保存を求めない。
    Scratch,
    /// コミットの説明のような、ほかのことに使う短い文。保存を求めない。
    Note,
    /// 編集器が作って見せる一覧。
    Listing,
    /// サイドバーの中身。バッファの一覧にも、使った順にも、外からも見えない。
    Panel,
    /// 履歴を再生して見せるための写し。`Panel` と同じく、一覧にも外からも見えない。ペインが見ているバッファになることも無い。
    Replica,
}

impl BufferKind {
    /// 使う人が開いたものではない。
    pub(crate) fn is_hidden(self) -> bool {
        matches!(self, Self::Panel | Self::Replica)
    }
}

/// 保存した状態。本文が同じでも、書き方が変われば保存し直す必要がある。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavePoint {
    version: Version,
    encoding: String,
    line_ending: LineEnding,
}

/// 本文と、その履歴とファイルの情報。カーソルは持たない (`View` が持つ)。
///
/// 本文の編集は `Doc` を通す。ここには履歴に残さない入れ替え (`reset`) だけを公開する。
#[derive(Debug)]
pub struct Buffer {
    pub kind: BufferKind,
    pub name: String,
    pub path: Option<PathBuf>,
    /// 保存に使う文字コードの名前。
    pub encoding: String,
    pub line_ending: LineEnding,
    pub language: &'static Language,
    pub read_only: bool,
    pub stamp: Option<FileStamp>,
    pub outside: Outside,
    /// 外での変更を取り込もうとしたときの、ファイルの様子。
    pub(crate) tried: Option<FileStamp>,
    /// ファイルの方の都合で、書き換えずに見せているか。使う人が決める `read_only` とは別に覚える。
    pub(crate) is_locked: bool,
    /// 名前だけで、まだ読んでいない。
    pub is_unread: bool,
    /// このバッファだけの折り返しの指定。無ければ設定に従う。
    pub truncate_lines: Option<bool>,
    /// 単語単位で折り返し、`C-a` `C-e` `C-k` も段を単位にする。
    pub visual_line: bool,
    /// このバッファだけの書体。空なら設定に従う。
    pub fonts: Vec<String>,
    /// 最後に見ていたビューのカーソル。別のペインで開いたときの初期位置。
    pub last_point: usize,
    /// このバッファだけのキー。
    pub(crate) layer: Option<Layer>,
    /// ファイルを持たないバッファが属するフォルダ。ここからファイルを探し、ブランチを出す。
    pub(crate) folder: Option<PathBuf>,
    /// ここで使うコマンドと、その名前。モードラインに出す。
    pub(crate) actions: &'static [(&'static str, &'static str)],
    /// 一覧なら、行ごとの行き先。
    pub(crate) listing: Option<Listing>,
    pub(crate) highlights: Highlights,
    /// 書式のある文書の見せ方と、それを作ったときの本文の版。
    form: Option<(u64, Rc<Form>)>,
    /// 書き換えられない範囲。
    protected: Vec<Span>,
    /// 書き足される出力の終わりにいるカーソルを、出力の後ろへ動かすか。
    has_output: bool,
    /// 書き換えを断った。
    refused: bool,
    text: Text,
    log: ChangeLog,
    markers: Markers,
    saved: SavePoint,
    pub(crate) history: History,
}

impl Buffer {
    /// 改行は LF にそろえる。改行が無ければ `default_ending`。
    pub fn new(
        name: impl Into<String>,
        content: String,
        encoding: String,
        default_ending: LineEnding,
    ) -> Self {
        let line_ending = LineEnding::detect(&content).unwrap_or(default_ending);
        let history = History::new();
        Self {
            kind: BufferKind::File,
            name: name.into(),
            path: None,
            saved: SavePoint { version: history.saved_version(), encoding: encoding.clone(), line_ending },
            encoding,
            line_ending,
            language: Language::plain(),
            read_only: false,
            tried: None,
            is_locked: false,
            stamp: None,
            outside: Outside::Same,
            is_unread: false,
            truncate_lines: None,
            visual_line: false,
            fonts: Vec::new(),
            last_point: 0,
            layer: None,
            folder: None,
            actions: &[],
            listing: None,
            highlights: Highlights::default(),
            form: None,
            protected: Vec::new(),
            has_output: false,
            refused: false,
            text: normalize_newlines(content).into(),
            log: ChangeLog::default(),
            markers: Markers::default(),
            history,
        }
    }

    /// まだ読んでいないファイル。
    pub(crate) fn unread(path: PathBuf, line_ending: LineEnding) -> Self {
        let mut buffer = Self { is_unread: true, ..Self::new("", String::new(), UTF8.into(), line_ending) };
        buffer.set_path(path);
        buffer
    }

    pub fn scratch(line_ending: LineEnding) -> Self {
        Self { kind: BufferKind::Scratch, ..Self::new("*scratch*", String::new(), UTF8.into(), line_ending) }
    }

    pub(crate) fn listing(name: &str, line_ending: LineEnding) -> Self {
        Self {
            kind: BufferKind::Listing,
            read_only: true,
            truncate_lines: Some(true),
            ..Self::new(name, String::new(), UTF8.into(), line_ending)
        }
    }

    /// ファイルにはしない、短い文を書く所。`layer` は、書き終えるためのキー。
    pub(crate) fn note(
        name: String,
        layer: Layer,
        actions: &'static [(&'static str, &'static str)],
        folder: PathBuf,
        line_ending: LineEnding,
    ) -> Self {
        let buffer = Self::new(name, String::new(), UTF8.into(), line_ending);
        Self { kind: BufferKind::Note, layer: Some(layer), folder: Some(folder), actions, ..buffer }
    }

    /// 前の方に出力が書き足され、終わりに打つバッファにする。
    pub(crate) fn with_output(self) -> Self {
        Self { has_output: true, ..self }
    }

    /// 比べるためだけの、書き換えられない写し。`path` は、元のファイル。
    pub(crate) fn snapshot(
        name: String,
        path: &Path,
        language: &'static Language,
        content: String,
        line_ending: LineEnding,
    ) -> Self {
        Self {
            kind: BufferKind::Note,
            read_only: true,
            language,
            folder: path.parent().map(Path::to_owned),
            ..Self::new(name, content, UTF8.into(), line_ending)
        }
    }

    /// 履歴を再生するための写し。本文も履歴も元と分け合うので、大きくても軽い。見た目に要ることだけを持つ。
    pub(crate) fn replica(of: &Self) -> Self {
        Self {
            kind: BufferKind::Replica,
            language: of.language,
            truncate_lines: of.truncate_lines,
            visual_line: of.visual_line,
            fonts: of.fonts.clone(),
            text: of.text.clone(),
            history: of.history.clone(),
            ..Self::new(String::new(), String::new(), String::new(), of.line_ending)
        }
    }

    /// サイドバーの中身。
    pub(crate) fn panel(title: &str, line_ending: LineEnding) -> Self {
        let (_, _, listing) = Page::default().finish();
        Self { kind: BufferKind::Panel, listing: Some(listing), ..Self::listing(title, line_ending) }
    }

    /// サイドバーに出しておく、一覧ではない中身。読み取り専用でなければ、文字を打てる。
    pub(crate) fn sidebar(title: &str, layer: Layer, read_only: bool, line_ending: LineEnding) -> Self {
        Self {
            kind: BufferKind::Panel,
            layer: Some(layer),
            read_only,
            visual_line: true,
            ..Self::new(title, String::new(), UTF8.into(), line_ending)
        }
    }

    /// サイドバーの一覧。行が項目なので、折り返さず、共通のキーが効く。
    pub(crate) fn is_panel_list(&self) -> bool {
        self.kind == BufferKind::Panel && self.listing.is_some()
    }

    /// 一覧の中身を入れ替える。
    pub(crate) fn fill(&mut self, page: Page, layer: Layer) {
        let (content, spans, listing) = page.finish();
        self.reset(content, UTF8.into());
        self.highlights = Highlights::new(self.log.seq(), spans);
        (self.layer, self.listing) = (Some(layer), Some(listing));
    }

    /// 一覧やプレビューのように、文字のキーで操作する。
    pub(crate) fn is_driven_by_keys(&self) -> bool {
        self.listing.is_some()
            || self.kind == BufferKind::Listing && self.layer.is_some()
            || self.kind == BufferKind::Panel && self.read_only
    }

    /// 書式のある文書にする。違う所だけを変えるので、見ている位置は残る。
    pub(crate) fn show_sheet(&mut self, sheet: Sheet) {
        let edits = self.text.difference(&sheet.text);
        let edits: Vec<_> = edits.iter().map(|c| (c.old.clone(), &sheet.text[c.new.clone()])).collect();
        if !edits.is_empty() {
            self.write_as_owner(&edits);
        }
        self.highlights = Highlights::new(self.log.seq(), sheet.spans);
        self.form = Some((self.log.seq(), Rc::new(sheet.form)));
    }

    /// 書式のある文書の見せ方。本文が書き換えられたら、もう当てはまらない。
    pub(crate) fn form(&self) -> Option<&Rc<Form>> {
        self.form.as_ref().filter(|(seq, _)| *seq == self.log.seq()).map(|(_, form)| form)
    }

    /// 一覧の、最初の項目の行頭。
    pub(crate) fn first_item(&self) -> usize {
        let first = self.listing.as_ref().and_then(|l| l.get(0)).map_or(0, |(line, _)| line);
        self.text().line_start(first)
    }

    /// 一覧の終わりに続ける。
    pub(crate) fn extend(&mut self, mut page: Page) {
        self.highlights.catch_up(&self.log);
        let (end, line) = (self.text.len(), self.text.line_count());
        let (content, spans) = (std::mem::take(&mut page.text), std::mem::take(&mut page.spans));
        self.apply(&[(end..end, format!("\n{content}"))]);
        self.highlights.extend(self.log.seq(), end + 1, spans);
        if let Some(listing) = &mut self.listing {
            listing.extend(line, page);
        }
    }

    pub fn set_path(&mut self, path: PathBuf) {
        self.form = None;
        self.name = paths::name_of(&path);
        // `a.rs` を `a.bak` にしても、中身は変わらない
        if let Some(language) = Language::known(&path) {
            self.set_language(language);
        }
        if self.layer.take().is_some() {
            // 一覧を書き出したら、ふつうに編集できるファイルになる
            (self.listing, self.read_only, self.truncate_lines) = (None, false, None);
            (self.actions, self.folder) = (&[], None);
            (self.has_output, self.protected) = (false, Vec::new());
            // 一覧の色は、言語が変わらなければ付け直されない
            self.highlights = Highlights::default();
        }
        self.kind = BufferKind::File;
        self.path = Some(path);
    }

    /// 色は、新しい文法で付け直されるまで消える。
    pub(crate) fn set_language(&mut self, language: &'static Language) {
        self.language = language;
        self.highlights = Highlights::default();
    }

    pub fn dir(&self) -> Option<&Path> {
        self.path.as_deref().map_or(self.folder.as_deref(), Path::parent)
    }

    pub fn text(&self) -> &Text {
        &self.text
    }

    pub fn log(&self) -> &ChangeLog {
        &self.log
    }

    pub fn is_modified(&self) -> bool {
        self.kind == BufferKind::File
            && (self.history.is_modified()
                || self.encoding != self.saved.encoding
                || self.line_ending != self.saved.line_ending)
    }

    /// 今の状態。書き始める直前に取る。
    pub fn save_point(&mut self) -> SavePoint {
        SavePoint {
            version: self.history.version(),
            encoding: self.encoding.clone(),
            line_ending: self.line_ending,
        }
    }

    /// `at` の状態を保存済みにする。その後の変更は未保存のまま残る。
    pub fn mark_saved(&mut self, at: SavePoint) {
        self.history.mark_saved(at.version);
        self.saved = at;
    }

    pub(crate) fn moments(&self) -> Vec<Moment> {
        self.history.moments()
    }

    pub fn undo_steps(&self) -> usize {
        self.history.len()
    }

    /// 本文を丸ごと入れ替え、履歴を捨てる (一覧の作り直し)。読み取り専用でも効く。
    pub(crate) fn reset(&mut self, content: String, encoding: String) {
        self.encoding = encoding;
        self.line_ending = LineEnding::detect(&content).unwrap_or(self.line_ending);
        self.text = normalize_newlines(content).into();
        self.protected.clear();
        self.log.reset();
        self.highlights = Highlights::default();
        self.history = History::new();
        self.last_point = self.text.floor(self.last_point);
        self.markers.follow(|at, _| self.text.floor(at));
        self.saved = self.save_point();
    }

    /// 読み直しの元にする、今の本文。
    pub(crate) fn basis(&self) -> Basis {
        Basis { text: self.text.clone(), seq: self.log.seq() }
    }

    /// 読み直しを頼んだときから、本文が変わっていないか。
    pub(crate) fn is_at(&self, basis: &Basis) -> bool {
        self.log.seq() == basis.seq
    }

    /// 読み直した本文にし、保存済みにする。違う所だけを 1 回の編集にする。
    pub(crate) fn reload(&mut self, revision: Revision, encoding: String, cursor: usize) {
        debug_assert!(self.is_at(&revision.basis));
        self.encoding = encoding;
        self.line_ending = revision.line_ending.unwrap_or(self.line_ending);
        if !revision.is_empty() {
            self.history.finish_group();
            self.text = revision.text().clone();
            let mut op = revision.op;
            (op.before, op.after) = (cursor, cursor);
            self.history.record(EditKind::Paste, op);
            self.history.finish_group();
            self.follow(revision.patch);
        }
        let now = self.save_point();
        self.mark_saved(now);
    }

    /// 範囲を書き換えられなくする。頭に入れることも断り、終わりに続けて打つことは断らない。
    ///
    /// 前の編集を戻すと範囲が崩れるので、undo の記録は捨てる。
    pub fn protect(&mut self, range: Range<usize>) {
        let range = self.markers.span(range);
        self.protected.push(range);
        self.history.forget();
    }

    /// 範囲の持ち主として書く。undo には残らず、前の編集も戻せなくなる。
    pub fn write_as_owner<S: AsRef<str>>(&mut self, edits: &[(Range<usize>, S)]) {
        self.history.forget();
        self.apply(edits);
    }

    /// 書き換えられない範囲の終わり。
    pub(crate) fn protected_end(&self) -> usize {
        self.protected.iter().map(|p| p.range().end).max().unwrap_or(0)
    }

    /// 持ち主として書き、頭からそこまでを書き換えられなくする。
    pub(crate) fn write_protected(&mut self, range: Range<usize>, text: &str) {
        let end = range.start + text.len();
        self.write_as_owner(&[(range, text)]);
        self.protected = vec![self.markers.span(0..end)];
    }

    /// ほかのビューの編集で、ちょうどそこに入った文字の、どちら側にカーソルが残るか。
    pub(crate) fn cursor_bias(&self) -> Bias {
        if self.has_output { Bias::After } else { Bias::Before }
    }

    /// 使う人の編集を受け付けるか。
    pub(crate) fn permits<S>(&mut self, edits: &[(Range<usize>, S)]) -> bool {
        let covers = |p: Range<usize>, r: &Range<usize>| {
            !p.is_empty() && r.start < p.end && (p.start < r.end || p.start == r.start)
        };
        let is_covered = |(r, _): &(Range<usize>, S)| self.protected.iter().any(|p| covers(p.range(), r));
        let refused = edits.iter().any(is_covered);
        self.refused |= refused;
        !refused
    }

    /// 断ったことを、まだ知らせていない。
    pub(crate) fn is_refused(&self) -> bool {
        self.refused
    }

    /// 前に呼んでから、書き換えを断ったか。
    pub fn take_refusal(&mut self) -> bool {
        std::mem::take(&mut self.refused)
    }

    /// 本文を変える入口。ほかに `reload` だけが、裏で編集し終えた本文と入れ替える。必ず記録を残し、印を動かす。
    ///
    /// 足す文字の改行は LF だけ。外から来たものは、位置を数える前に、受け取った所でそろえておく。
    pub(crate) fn apply<S: AsRef<str>>(&mut self, edits: &[(Range<usize>, S)]) -> &Patch {
        debug_assert!(edits.iter().all(|(_, text)| !text.as_ref().contains('\r')), "改行がそろっていない");
        let patch = self.text.edit(edits);
        self.follow(patch)
    }

    /// 本文が変わったことを記録し、印を動かす。
    fn follow(&mut self, patch: Patch) -> &Patch {
        self.last_point = patch.shift(self.last_point, self.cursor_bias());
        self.markers.follow(|at, bias| patch.shift(at, bias));
        self.log.push(patch)
    }

    /// 本文に付いて動かしている位置の数。捨てたものが溜まっていないことを、試験で確かめる。
    pub fn tracked_positions(&self) -> usize {
        self.markers.len()
    }

    /// 本文に付いて動く位置。ちょうどそこに入った文字の前に残る。
    pub(crate) fn marker(&mut self, at: usize) -> Marker {
        self.markers.marker(at, Bias::Before)
    }

    /// ちょうどその位置に足した文字の、後ろへ動く印。その位置から始まるものを指す。
    pub(crate) fn marker_of_start(&mut self, at: usize) -> Marker {
        self.markers.marker(at, Bias::After)
    }

    /// 本文に付いて動く範囲。
    pub(crate) fn span(&mut self, range: Range<usize>) -> Span {
        self.markers.span(range)
    }

    /// 編集の後始末。色を今の本文に合わせ、読み手が追い付いた記録を捨てる。
    pub(crate) fn settle(&mut self) {
        self.highlights.catch_up(&self.log);
        self.log.trim();
    }
}

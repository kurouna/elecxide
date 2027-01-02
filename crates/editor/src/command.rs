//! コマンドの宣言と、実行するときに渡すもの。

use std::time::Duration;

use std::ops::Range;

use bitflags::bitflags;
use constants::editing::{MAX_REPEAT, MAX_REPEAT_BYTES};
use text::display_width;
use transform::deindent;

use crate::display::Rows;
use crate::editor::Editor;
use crate::event::Request;
use crate::model::doc::Doc;
use crate::model::kill_ring::{Kill, KillSide};
use crate::model::listing::Target;
use crate::model::view::View;
use crate::outside::host::{Host, TextMeasure};

/// 失敗の理由。エコー行に出すのは dispatcher だけ。
pub type CommandResult = Result<(), String>;

bitflags! {
    /// dispatcher がまとめて行う処理の印。
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Traits: u16 {
        /// 本文を変える。読み取り専用のバッファでは実行しない。
        const EDITS = 1;
        /// キルする。続けて実行したキルは 1 つにつながる。
        const KILLS = 1 << 1;
        /// 縦に動く。続けて動く間は横の位置を保つ。
        const VERTICAL = 1 << 2;
        /// ミニバッファの中でも使える。
        const FIELD = 1 << 3;
        /// 「直前のコマンド」に数えない (前置引数、`M-x`)。
        const TRANSPARENT = 1 << 4;
        /// 画面の構成を変える。変わっていれば winner の履歴に残す。
        const WINDOWS = 1 << 5;
        /// 選択範囲に働く。無ければ、引数を尋ねる前に断る。
        const REGION = 1 << 6;
        /// キーや問い合わせからだけ使い、`M-x` の候補には出さない。
        const INTERNAL = 1 << 7;
        /// 本文のペインで働く。サイドバーを選んでいれば、本文に移ってから引数を尋ねる。
        const TEXT = 1 << 8;
        /// 前置引数を付けたときだけ、本文を変える。そのときは `EDITS` と同じに断る。
        const PREFIX_EDITS = 1 << 9;
        /// 検索や問い合わせの途中でも使え、それを終わらせない。
        const ASIDE = 1 << 10;
    }
}

pub struct CommandSpec {
    pub name: &'static str,
    pub doc: &'static str,
    pub traits: Traits,
    /// 足りない引数は、ミニバッファで順に尋ねる。
    pub args: &'static [ArgSpec],
    /// 何についての頼みか。始めに 1 度だけ決めるので、尋ねている間に変わらない。無ければ、カーソルのある行のもの。
    pub(crate) subject: fn(&Editor) -> Option<Target>,
    /// 実行できない理由があれば、引数を尋ねる前に断る。
    pub(crate) requires: fn(&Editor) -> CommandResult,
    pub(crate) run: fn(&mut Context<'_>) -> CommandResult,
    /// 尋ねている途中でやめたときの後始末。
    pub(crate) aborted: fn(&mut Editor),
}

impl CommandSpec {
    pub(crate) const fn new(
        name: &'static str,
        doc: &'static str,
        traits: Traits,
        run: fn(&mut Context<'_>) -> CommandResult,
    ) -> Self {
        Self { name, doc, traits, args: &[], subject: |_| None, requires: |_| Ok(()), run, aborted: |_| {} }
    }

    pub(crate) const fn args(mut self, args: &'static [ArgSpec]) -> Self {
        self.args = args;
        self
    }

    pub(crate) const fn subject(mut self, subject: fn(&Editor) -> Option<Target>) -> Self {
        self.subject = subject;
        self
    }

    pub(crate) const fn requires(mut self, requires: fn(&Editor) -> CommandResult) -> Self {
        self.requires = requires;
        self
    }

    pub(crate) const fn aborted(mut self, aborted: fn(&mut Editor)) -> Self {
        self.aborted = aborted;
        self
    }
}

impl std::fmt::Debug for CommandSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

/// 引数の種類。補完と確定のしかたが決まる。
#[derive(Clone, Copy, Debug)]
pub enum Source {
    /// 自由な文字。履歴を分ける名前を持ち、空なら残さない。
    Text(&'static str),
    /// 1 文字を打った時点で確定する。日本語でもよい。
    Char,
    /// `Char` と同じだが、変換を通さずキーの文字をそのまま受ける。
    Key,
    /// このうちの 1 文字。
    Choice(&'static str),
    /// 候補から選ぶ。
    Pick(&'static Picker),
    File,
}

/// 候補の出し方。
#[derive(Debug)]
pub struct Picker {
    /// 履歴を分ける名前。空なら残さない。
    pub(crate) history: &'static str,
    /// 打ち込んだ文字に合う候補。良いものから。
    pub(crate) candidates: fn(&Ask<'_>, &str) -> Vec<Candidate>,
    pub(crate) accepts: Accepts,
    /// 候補を出したときに選んでおくもの。
    pub(crate) select: fn(&Ask<'_>, &str, &[Candidate]) -> Option<usize>,
}

/// 初めは何も選ばない。
pub(crate) const NOTHING: fn(&Ask<'_>, &str, &[Candidate]) -> Option<usize> = |_, _, _| None;

/// 選べるもの。見せる文字と、コマンドに渡す値を別にできる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub value: String,
    label: Option<String>,
}

impl Candidate {
    pub fn labelled(value: String, label: String) -> Self {
        Self { value, label: Some(label) }
    }

    pub fn label(&self) -> &str {
        self.label.as_ref().unwrap_or(&self.value)
    }
}

impl<S: Into<String>> From<S> for Candidate {
    fn from(value: S) -> Self {
        Self { value: value.into(), label: None }
    }
}

/// 候補を選ばずに確定したとき、打ち込んだ文字をどう受けるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Accepts {
    /// 候補の 1 つに決まらなければ断る。
    One,
    /// 受けない。
    Selected,
    /// そのまま受ける。
    Anything,
}

/// 尋ねる時点で分かっていること。
#[derive(Clone, Copy)]
pub(crate) struct Ask<'a> {
    pub editor: &'a Editor,
    pub command: &'static CommandSpec,
    pub prefix: Option<Prefix>,
    /// これまでに集まった引数。
    pub args: &'a [String],
    /// 何についての頼みか。始めたときに決めたもので、尋ねている間に一覧やバッファが変わっても、別のものに替わらない。
    pub subject: Option<&'a Target>,
}

pub struct ArgSpec {
    pub source: Source,
    pub(crate) label: fn(&Ask<'_>) -> String,
    /// 最初から入れておく文字。
    pub(crate) initial: fn(&Ask<'_>) -> String,
    /// 確定した文字を調べて直す。誤りなら閉じずに理由を出す。
    pub(crate) check: fn(&Ask<'_>, String) -> Result<String, String>,
    /// 尋ねる必要があるか。無ければ空文字で埋める。
    pub(crate) needed: fn(&Ask<'_>) -> bool,
    /// 尋ね始めるときに、候補を集める仕事を始める。閉じれば止める。
    pub(crate) prepare: Option<fn(&mut Editor) -> Option<Request>>,
    /// 初めの候補が届くまで見せておく言葉。
    pub(crate) waiting: Option<fn(&Ask<'_>) -> String>,
    /// 選んでいる候補を、確定する前に見せる。やめたら元の所へ戻る。
    pub(crate) preview: Option<fn(&mut Editor, &str)>,
    /// 候補の値の横に添える、説明と、右端に寄せる文字。見えている候補についてだけ求める。
    pub(crate) about: Option<fn(&Ask<'_>, &str) -> [String; 2]>,
    /// 答える前に読んでほしいこと。問いは 1 行なので、長いものは上に並べる。
    pub(crate) details: Option<fn(&Ask<'_>) -> Vec<String>>,
    /// 打つのがこれだけ止まったら確定する。
    pub(crate) pause: Option<Duration>,
    /// 日本語の無い名前を尋ねる。変換を通さずに打つ。
    pub(crate) is_latin: bool,
    /// 前置引数に数を打ってあれば、尋ねずにそれを使う。
    pub(crate) takes_prefix: bool,
}

impl Source {
    /// 1 文字で確定する。
    pub(crate) fn is_single(&self) -> bool {
        matches!(self, Self::Char | Self::Key | Self::Choice(_))
    }

    /// 履歴を分ける名前。空なら残さない。
    pub(crate) fn history(&self) -> &'static str {
        match self {
            Self::Text(history) => history,
            Self::File => "file",
            Self::Pick(picker) => picker.history,
            Self::Char | Self::Key | Self::Choice(_) => "",
        }
    }
}

impl ArgSpec {
    pub(crate) const fn new(source: Source, label: fn(&Ask<'_>) -> String) -> Self {
        Self {
            source,
            label,
            initial: |_| String::new(),
            check: |_, s| Ok(s),
            needed: |_| true,
            prepare: None,
            waiting: None,
            preview: None,
            about: None,
            details: None,
            pause: None,
            is_latin: false,
            takes_prefix: false,
        }
    }

    pub(crate) const fn initial(mut self, initial: fn(&Ask<'_>) -> String) -> Self {
        self.initial = initial;
        self
    }

    pub(crate) const fn check(mut self, check: fn(&Ask<'_>, String) -> Result<String, String>) -> Self {
        self.check = check;
        self
    }

    pub(crate) const fn needed(mut self, needed: fn(&Ask<'_>) -> bool) -> Self {
        self.needed = needed;
        self
    }

    pub(crate) const fn prepare(mut self, prepare: fn(&mut Editor) -> Option<Request>) -> Self {
        self.prepare = Some(prepare);
        self
    }

    pub(crate) const fn waiting(mut self, waiting: fn(&Ask<'_>) -> String) -> Self {
        self.waiting = Some(waiting);
        self
    }

    pub(crate) const fn preview(mut self, preview: fn(&mut Editor, &str)) -> Self {
        self.preview = Some(preview);
        self
    }

    pub(crate) const fn about(mut self, about: fn(&Ask<'_>, &str) -> [String; 2]) -> Self {
        self.about = Some(about);
        self
    }

    pub(crate) const fn details(mut self, details: fn(&Ask<'_>) -> Vec<String>) -> Self {
        self.details = Some(details);
        self
    }

    pub(crate) const fn latin(mut self) -> Self {
        self.is_latin = true;
        self
    }

    pub(crate) const fn or_prefix(mut self) -> Self {
        self.takes_prefix = true;
        self
    }

    pub(crate) const fn pause(mut self, pause: Duration) -> Self {
        self.pause = Some(pause);
        self
    }
}

/// 前置引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prefix {
    /// `C-u` だけ (押した回数ぶん 4 倍)。
    Universal(i64),
    /// `C-u 12` のように打った数。
    Number(i64),
}

impl Prefix {
    pub fn value(self) -> i64 {
        match self {
            Self::Universal(n) | Self::Number(n) => n.clamp(-MAX_REPEAT, MAX_REPEAT),
        }
    }

    /// 打った数。`C-u` だけなら無い。
    pub fn typed(self) -> Option<i64> {
        matches!(self, Self::Number(_)).then(|| self.value())
    }
}

/// `1 line` や `2 lines`、`2 matches` のような、数えたもの。
pub(crate) fn counted(n: usize, what: &str) -> String {
    let end = match what {
        _ if n == 1 => "",
        what if what.ends_with("ch") => "es",
        _ => "s",
    };
    format!("{n} {what}{end}")
}

/// 前置引数の回数だけ並べる。回数の掛かる文字列は、必ずここで作る。
pub(crate) fn repeated(s: &str, count: i64) -> Result<String, String> {
    let count = usize::try_from(count).unwrap_or(0);
    // 1 度だけなら、もうあるものを写すだけ
    if count > 1 && s.len().saturating_mul(count) > MAX_REPEAT_BYTES {
        return Err(format!("Too long: over {MAX_REPEAT_BYTES} bytes at once"));
    }
    Ok(s.repeat(count))
}

/// コマンドに渡すもの一式。
pub(crate) struct Context<'a> {
    pub editor: &'a mut Editor,
    pub host: &'a mut dyn Host,
    pub prefix: Option<Prefix>,
    pub args: &'a [String],
    /// 実行しているコマンドの名前。
    pub command: &'static str,
    /// 直前のコマンド。
    pub previous: Option<&'static CommandSpec>,
    /// 何についての頼みか。始めたときに決めたもの。
    pub subject: Option<Target>,
}

impl Context<'_> {
    /// 今の入力先 (選んでいるペイン、開いていればミニバッファ)。
    pub fn doc(&mut self) -> Doc<'_> {
        self.editor.doc()
    }

    pub fn echo(&mut self, message: impl Into<String>) {
        self.editor.echo(message);
    }

    /// 繰り返しの回数。前置引数が無ければ 1。
    pub fn count(&self) -> i64 {
        self.prefix.map_or(1, Prefix::value)
    }

    /// 今の頼みの中で、ほかのコマンドの中身を働かせる。
    pub fn call(&mut self, name: &str) -> CommandResult {
        let spec = self.editor.catalog.get(name).ok_or_else(|| format!("Unknown command: {name}"))?;
        (spec.run)(self)
    }

    pub fn number(&self) -> Option<i64> {
        self.prefix.map(Prefix::value)
    }

    pub fn arg(&self, n: usize) -> &str {
        self.args.get(n).map_or("", String::as_str)
    }

    pub fn follows(&self, names: &[&str]) -> bool {
        self.previous.is_some_and(|p| names.contains(&p.name))
    }

    /// 今の入力先を、段の並びとして使う。ミニバッファは折り返さない。
    pub fn on_screen<R>(&mut self, body: impl FnOnce(&Rows<'_>, &mut View) -> R) -> R {
        let host: &dyn TextMeasure = self.host;
        let layout = self.editor.layout(self.editor.input_place(), host);
        let doc = self.editor.doc();
        body(&Rows::new(doc.buffer.text(), layout), doc.view)
    }

    /// `n` 回。2 回以上なら 1 回の undo にまとめる。
    pub fn repeat(&mut self, n: i64, mut step: impl FnMut(&mut Doc<'_>)) {
        let mut doc = self.doc();
        if n == 1 {
            step(&mut doc);
        } else if n > 1 {
            doc.transaction(|doc| {
                for _ in 0..n {
                    let before = (doc.buffer.log().seq(), doc.cursor());
                    step(doc);
                    // もう先が無い。残りの回数は何も変えない
                    if before == (doc.buffer.log().seq(), doc.cursor()) {
                        break;
                    }
                }
            });
        }
    }

    /// 本文を変えずに、範囲をキルリングへ入れる。直前もキルならつなぐ。
    pub fn save_kill(&mut self, range: Range<usize>, side: KillSide) {
        let killed = self.text_to_kill(range);
        self.keep_kill(killed, side);
    }

    fn text_to_kill(&mut self, range: Range<usize>) -> String {
        let options = self.editor.settings().clone();
        let text = self.doc().text().clone();
        let mut killed = text.slice(range.clone()).into_owned();
        if options.kill_ring_deindent {
            let before = text.slice(text.line_start(text.line_of(range.start))..range.start);
            let column = display_width(&before, options.tab_width);
            killed = deindent(&killed, column, options.tab_width);
        }
        killed
    }

    fn keep_kill(&mut self, killed: String, side: KillSide) {
        if self.previous.is_some_and(|p| p.traits.contains(Traits::KILLS)) {
            self.editor.kill_ring.append(&killed, side);
        } else {
            self.editor.kill_ring.push(killed);
        }
        self.export_kill();
    }

    /// ほかのアプリが写したものがあれば、キルリングの先頭に積む。貼り付ける前に呼ぶ。
    pub fn import_kill(&mut self) {
        if self.editor.settings().clipboard_integration
            && let Some(outside) = self.host.clipboard().map(Kill::from)
            && self.editor.kill_ring.current().is_none_or(|k| k.text != outside.text)
        {
            self.editor.kill_ring.push(outside);
        }
    }

    /// キルリングの先頭を OS のクリップボードへ送る。
    pub fn export_kill(&mut self) {
        if self.editor.settings().clipboard_integration
            && let Some(top) = self.editor.kill_ring.current()
        {
            self.host.set_clipboard(&top.text);
        }
    }

    pub fn kill(&mut self, range: Range<usize>, side: KillSide) {
        if range.is_empty() {
            return;
        }
        let killed = self.text_to_kill(range.clone());
        // キルは続けても 1 回ずつ戻せるようにする
        self.doc().transaction(|doc| doc.delete(range));
        // 消せなかったものが、消えたものに混ざらないようにする
        if !self.doc().buffer.is_refused() {
            self.keep_kill(killed, side);
        }
    }
}

//! ミニバッファ。1 行の本文を持つ普通のバッファなので、編集のコマンドがそのまま効く。

use std::ops::Range;

use std::path::PathBuf;

use constants::files::UTF8;
use settings::Settings;
use text::LineEnding;

use crate::command::{ArgSpec, Candidate, CommandSpec, Prefix, Source};
use crate::event::{DirEntry, Request};
use crate::input::prompt::completion;
use crate::input::prompt::jump::{Jump, jump};
use crate::model::buffer::{Buffer, BufferId};
use crate::model::doc::Doc;
use crate::model::listing::Target;
use crate::model::undo::EditKind;
use crate::model::view::View;
use crate::window::layout::WindowId;

/// 一覧を取ったフォルダ。
#[derive(Debug)]
pub(crate) struct Listing {
    pub dir: PathBuf,
    pub request: Request,
    /// 届くまでは空。
    pub entries: Vec<DirEntry>,
}

#[derive(Debug)]
pub(crate) struct Minibuffer {
    /// 確定したら実行するコマンドと、これまでに集まった引数。
    pub command: &'static CommandSpec,
    pub args: Vec<String>,
    pub prefix: Option<Prefix>,
    /// 尋ね始めたときに一覧で選んでいた行き先。
    pub subject: Option<Target>,
    /// 尋ね始める前の「直前のコマンド」。
    pub previous: Option<&'static CommandSpec>,
    /// 尋ね始めたときの、マクロの記録の長さ。
    pub recorded_at: usize,
    pub label: String,
    pub buffer: Buffer,
    pub view: View,
    pub candidates: Vec<Candidate>,
    pub selected: Option<usize>,
    pub listing: Option<Listing>,
    /// 受け付けなかった理由。次の打鍵で消える。
    pub notice: Option<String>,
    /// 初めの候補を待っている間の言葉。`notice` と違い、打っても消えない。
    pub waiting: Option<String>,
    /// 履歴の何番目を見ているか。
    pub history_at: Option<usize>,
    /// 履歴をたどり始める前に打ってあった文字。
    pub unsent: String,
    /// 候補を作ったときの版。
    pub completed_at: Option<u64>,
    /// 最後に候補を作った入力の版。候補だけが増えたのと見分ける。
    pub typed_at: Option<u64>,
    /// 候補を見せる前のペイン。
    pub origin: Option<(WindowId, View)>,
    /// いま見せている候補。
    pub shown: Option<String>,
    /// 試している設定。閉じれば消える。
    pub trial: Option<Box<Settings>>,
    /// 候補を集めている仕事。
    pub task: Option<Request>,
    /// 打つのが止まるのを待っている。
    pub pause: Option<Request>,
}

impl Minibuffer {
    /// 打った文字の後ろに見せる言葉。
    pub fn told(&self) -> Option<&str> {
        self.notice.as_deref().or(self.waiting.as_deref())
    }

    /// 本物のバッファとは重ならない番号。
    pub const ID: BufferId = BufferId(u32::MAX);

    pub fn new(command: &'static CommandSpec, args: Vec<String>, label: String, initial: String) -> Self {
        let mut buffer = Buffer::new("*minibuffer*", initial, UTF8.into(), LineEnding::Lf);
        buffer.last_point = buffer.text().len();
        Self {
            view: View::new(Self::ID, &buffer),
            buffer,
            command,
            args,
            prefix: None,
            subject: None,
            previous: None,
            recorded_at: 0,
            label,
            candidates: Vec::new(),
            selected: None,
            listing: None,
            notice: None,
            waiting: None,
            history_at: None,
            unsent: String::new(),
            completed_at: None,
            typed_at: None,
            origin: None,
            shown: None,
            trial: None,
            task: None,
            pause: None,
        }
    }

    pub fn spec(&self) -> &'static ArgSpec {
        &self.command.args[self.args.len()]
    }

    pub fn input(&self) -> String {
        self.buffer.text().to_string()
    }

    pub fn set_input(&mut self, input: &str) {
        let len = self.buffer.text().len();
        let mut doc = Doc { buffer: &mut self.buffer, view: &mut self.view };
        doc.replace_to(0..len, input, EditKind::Paste, input.len());
    }

    /// 今 `typed` に打ったか貼った文字がパスを始め直すなら、前を消し、打つ前に入っていた文字を返す。
    ///
    /// 打った分と、1 回の undo にまとめる。
    pub fn start_over(&mut self, typed: Range<usize>) -> Option<String> {
        if !matches!(self.spec().source, Source::File) {
            return None;
        }
        let mut input = self.input();
        let Jump { kept, head } = jump(&input, typed.clone(), std::path::is_separator('\\'))?;
        let cursor = self.view.cursor.clamp(kept.start, kept.end) - kept.start + head.len();
        let group = self.buffer.history.next_id().saturating_sub(1);
        let mut doc = Doc { buffer: &mut self.buffer, view: &mut self.view };
        doc.replace_to(0..input.len(), &(head + &input[kept]), EditKind::Paste, cursor);
        self.buffer.history.merge_since(group);
        input.truncate(typed.start);
        Some(input)
    }

    pub fn select(&mut self, steps: i64) {
        let len = self.candidates.len() as i64;
        if len > 0 {
            let from = self.selected.map_or(if steps > 0 { -1 } else { 0 }, |s| s as i64);
            self.selected = Some((from + steps).rem_euclid(len) as usize);
        }
    }

    /// 1 画面 (`rows` 段) だけ送り、その頭を選ぶ。端では、端のものを選んで止まる。
    pub fn turn(&mut self, direction: i64, rows: usize) {
        let Some(last) = self.candidates.len().checked_sub(1) else { return };
        let page = (self.selected.unwrap_or(0) / rows) as i64 + direction;
        let top = usize::try_from(page).map_or(0, |page| page * rows);
        self.selected = Some(top.min(last));
    }

    /// 選んでいるのが、候補の何番目か。候補が無ければ空。
    pub fn count(&self) -> String {
        match (self.selected, self.candidates.len()) {
            (_, 0) => String::new(),
            (None, total) => format!("-/{total}"),
            (Some(at), total) => format!("{}/{total}", at + 1),
        }
    }

    /// 選んでいる候補の値。
    pub fn selected(&self) -> Option<&str> {
        self.candidates.get(self.selected?).map(|c| &*c.value)
    }

    /// Tab。共通の部分まで補い、補えるものが無ければ候補を順に選ぶ。`typed` は候補と比べる部分。
    pub fn complete(&mut self, keep: &str, typed: &str) {
        // 見せているものと違う値は、打ち込むものではない
        let is_typed = self.candidates.iter().all(|c| c.label().starts_with(&c.value));
        let candidates: Vec<&str> = self.candidates.iter().filter(|_| is_typed).map(|c| &*c.value).collect();
        match completion::common_prefix(&candidates, typed) {
            Some(common) => self.set_input(&format!("{keep}{common}")),
            None => self.select(1),
        }
    }
}

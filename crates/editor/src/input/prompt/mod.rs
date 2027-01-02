//! 足りない引数をミニバッファで尋ねる。候補を出し、選んだものを見せ、確定したら実行する。

pub(crate) mod completion;
pub(crate) mod jump;
pub(crate) mod minibuffer;

use std::collections::BTreeMap;

use constants::editing::PROMPT_HISTORY_MAX;
use serde_json::{Map, Value, json};

use crate::command::{Accepts, Ask, Candidate, CommandResult, CommandSpec, Prefix, Source};
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{Input, Pick, Reply, Request, Task};
use crate::input::keys::{Chord, Key};
use crate::input::mode::Mode;
use crate::input::prompt::minibuffer::{Listing, Minibuffer};
use crate::model::listing::Target;
use crate::outside::host::Host;
use crate::outside::jobs::Answer;

/// 名前で実行したコマンドの種類。
pub(crate) const COMMANDS: &str = "command";
/// 次に起動したときのために覚える名前。
const RECENT_COMMANDS: &str = "recentCommands";

/// 前に答えた文字。種類ごとに、新しいものが先。
#[derive(Debug, Default)]
pub(crate) struct PromptHistory(BTreeMap<&'static str, Vec<String>>);

impl PromptHistory {
    pub fn get(&self, kind: &str, n: usize) -> Option<&str> {
        self.0.get(kind)?.get(n).map(String::as_str)
    }

    pub fn all(&self, kind: &str) -> &[String] {
        self.0.get(kind).map_or(&[], Vec::as_slice)
    }

    /// 先頭が変わったら真。
    fn add(&mut self, kind: &'static str, value: String) -> bool {
        let history = self.0.entry(kind).or_default();
        if history.first() == Some(&value) {
            return false;
        }
        history.retain(|h| *h != value);
        history.insert(0, value);
        history.truncate(PROMPT_HISTORY_MAX);
        true
    }
}

fn refusal(choices: &str) -> String {
    let choices: Vec<_> = choices.chars().map(String::from).collect();
    format!("Please answer {}", choices.join(" or "))
}

impl Editor {
    pub(crate) fn ask(
        &mut self,
        subject: Option<Target>,
        spec: &'static CommandSpec,
        prefix: Option<Prefix>,
        args: Vec<String>,
    ) {
        let arg = &spec.args[args.len()];
        let asking = Ask { editor: self, command: spec, prefix, args: &args, subject: subject.as_ref() };
        let (label, initial) = ((arg.label)(&asking), (arg.initial)(&asking));
        let waiting = arg.waiting.map(|waiting| waiting(&asking));
        let task = arg.prepare.and_then(|prepare| prepare(self));
        self.mode = Mode::Prompt(Box::new(Minibuffer {
            prefix,
            subject,
            task,
            waiting,
            previous: self.keyboard.last_command,
            recorded_at: self.keyboard.macros.sequence_start(),
            ..Minibuffer::new(spec, args, label, initial)
        }));
    }

    /// 渡された引数を、尋ねたときと同じように確かめる。
    pub(crate) fn checked(
        &self,
        command: &'static CommandSpec,
        prefix: Option<Prefix>,
        given: Vec<String>,
    ) -> Result<Vec<String>, String> {
        let subject = self.subject_of(command);
        let mut args = Vec::with_capacity(given.len());
        for value in given {
            let arg = command.args.get(args.len());
            let arg = arg.ok_or_else(|| format!("Too many arguments for {}", command.name))?;
            let ask = Ask { editor: self, command, prefix, args: &args, subject: subject.as_ref() };
            let value = match arg.source {
                _ if !(arg.needed)(&ask) => String::new(),
                Source::Choice(choices) if value.chars().count() != 1 || !choices.contains(&value) => {
                    return Err(refusal(choices));
                }
                _ => (arg.check)(&ask, value)?,
            };
            args.push(value);
        }
        Ok(args)
    }

    pub(crate) fn asking<'a>(&'a self, mb: &'a Minibuffer) -> Ask<'a> {
        Ask {
            editor: self,
            command: mb.command,
            prefix: mb.prefix,
            args: &mb.args,
            subject: mb.subject.as_ref(),
        }
    }

    pub(crate) fn notice(&mut self, message: impl Into<String>) {
        if let Some(mb) = self.mode.prompt_mut() {
            mb.notice = Some(message.into());
        }
    }

    /// 候補を集めている仕事 `task` から、まだ何も届いていない。
    pub(crate) fn is_still_waiting(&self, task: Request) -> bool {
        self.mode.prompt().is_some_and(|mb| mb.task == Some(task) && mb.waiting.is_some())
    }

    /// 候補を集めている仕事 `task` を待つ間の言葉を替える。もう届き始めていれば、替えない。
    pub(crate) fn still_waiting(&mut self, task: Request, words: String) {
        if self.is_still_waiting(task) {
            self.mode.prompt_mut().into_iter().for_each(|mb| mb.waiting = Some(words.clone()));
        }
    }

    /// 仕事 `task` から候補が届いた。その問いがもう閉じていれば、何もしない。
    pub(crate) fn candidates_came(&mut self, task: Request, notice: Option<String>) {
        if let Some(mb) = self.mode.prompt_mut().filter(|mb| mb.task == Some(task)) {
            (mb.completed_at, mb.waiting, mb.notice) = (None, None, notice);
        }
    }

    /// マクロが、候補のそろうのを待っている。そろう前に選ぶと、記録したときと違うものになる。
    pub(crate) fn is_macro_choosing(&self) -> bool {
        let Some(mb) = self.mode.prompt().filter(|_| self.keyboard.is_running_macro()) else { return false };
        [mb.task, mb.listing.as_ref().map(|l| l.request)]
            .into_iter()
            .flatten()
            .any(|job| self.is_running(job))
    }

    /// 閉じて、尋ねる前の状態に戻す。
    pub(crate) fn close_minibuffer(&mut self) -> Option<Minibuffer> {
        self.show_origin();
        let mb = self.mode.take_prompt()?;
        for request in [mb.task, mb.pause, mb.listing.as_ref().map(|l| l.request)].into_iter().flatten() {
            self.cancel(request);
        }
        self.keyboard.last_command = mb.previous;
        self.keyboard.macros.resume_sequence(mb.recorded_at);
        Some(mb)
    }

    /// 答えずに閉じる。尋ねていたコマンドにも、答えが無かったことを伝える。
    pub(crate) fn abort_minibuffer(&mut self) {
        if let Some(asked) = self.close_minibuffer() {
            (asked.command.aborted)(self);
        }
    }

    /// 候補を見せるために変えたものを、元に戻す。
    fn show_origin(&mut self) {
        let Some(mb) = self.mode.prompt_mut() else { return };
        (mb.shown, mb.trial) = (None, None);
        let Some((window, origin)) = mb.origin.take() else { return };
        self.display.locus = None;
        if let Some(view) = self.windows.view_mut(window).filter(|v| v.buffer == origin.buffer) {
            *view = origin;
            view.catch_up(&self.buffers[view.buffer]);
        }
    }

    /// 選んでいる候補か、候補の無い問いなら打った文字を、確定する前に見せる。
    fn preview(&mut self) {
        let Some(mb) = self.mode.prompt() else { return };
        let Some(preview) = mb.spec().preview else { return };
        let selected = match mb.spec().source {
            Source::Text(_) => Some(mb.input()),
            _ => mb.selected().map(str::to_owned),
        };
        if mb.shown == selected {
            return;
        }
        self.show_origin();
        let Some(value) = selected else { return };
        let origin = (self.windows.focus(), self.view().clone());
        if let Some(mb) = self.mode.prompt_mut() {
            (mb.origin, mb.shown) = (Some(origin), Some(value.clone()));
        }
        preview(self, &value);
        self.display.reveal = true;
    }

    /// マクロを記録しているか、打ち直しているところ。
    pub(crate) fn is_in_macro(&self) -> bool {
        self.keyboard.macros.is_recording() || self.keyboard.is_running_macro()
    }

    /// 1 文字打てば、それで答えたことになる問いか。
    pub fn answers_with_a_letter(&self) -> bool {
        self.mode.prompt().is_some_and(|mb| mb.spec().source.is_single())
    }

    /// この番号の候補を選べるか。
    pub fn can_accept(&self, at: usize) -> bool {
        !self.is_in_macro() && self.mode.prompt().is_some_and(|mb| at < mb.candidates.len())
    }

    /// 候補をマウスで選ぶ。
    pub(crate) fn pick(&mut self, pick: Pick, host: &mut dyn Host) {
        if self.is_in_macro() {
            // 番号で残しても、次に打つときの候補が同じとは限らない
            if !matches!(pick, Pick::Point(_)) {
                self.notice("Choose with the keys while recording a macro");
            }
            return;
        }
        self.keyboard.cancel();
        let rows = self.candidate_rows();
        let Some(mb) = self.mode.prompt_mut() else { return };
        match pick {
            Pick::Turn(direction) => mb.turn(direction, rows),
            Pick::Point(at) | Pick::Accept(at) if at < mb.candidates.len() => mb.selected = Some(at),
            // 見えている間に、候補が減った
            Pick::Point(_) | Pick::Accept(_) => return,
        }
        if let Pick::Accept(_) = pick {
            self.accept(host);
        }
    }

    /// 打ち込んだ内容で確定する。受け付けられなければ、理由を出して開いたままにする。
    pub(crate) fn accept(&mut self, host: &mut dyn Host) {
        let Some(mb) = self.mode.prompt() else { return };
        let (typed, selected) = (mb.input(), mb.selected().map(str::to_owned));
        let value = match mb.spec().source {
            Source::Text(_) => Ok(typed),
            Source::Char | Source::Key if typed.is_empty() => Err("Type a character".into()),
            Source::Char | Source::Key => Ok(typed),
            Source::Choice(choices) => {
                let answer = typed.to_lowercase();
                if answer.chars().count() == 1 && choices.contains(&answer) {
                    Ok(answer)
                } else {
                    self.mode.prompt_mut().into_iter().for_each(|m| m.set_input(""));
                    Err(refusal(choices))
                }
            }
            Source::Pick(picker) => match (selected, picker.accepts) {
                (Some(selected), _) => Ok(selected),
                (None, Accepts::Anything) => Ok(typed),
                (None, Accepts::Selected) => Err("[No match]".into()),
                (None, Accepts::One) => {
                    let all = (picker.candidates)(&self.asking(mb), "");
                    // 見えている名前で決める。値を打っても、それと分かる
                    let label = completion::resolve(all.iter().map(Candidate::label), &typed);
                    let is_meant = |c: &&Candidate| label.map_or(c.value == typed.trim(), |l| l == c.label());
                    let meant = all.iter().find(is_meant).map(|c| c.value.clone());
                    meant.ok_or_else(|| label.err().unwrap_or_default().to_owned())
                }
            },
            Source::File => match selected {
                Some(name) => {
                    let path = paths::split_name(&typed).0.to_owned() + &name;
                    if name.ends_with(std::path::is_separator) {
                        // フォルダは開かずに、その中へ入る
                        self.mode.prompt_mut().into_iter().for_each(|m| m.set_input(&path));
                        return;
                    }
                    Ok(path)
                }
                None => Ok(typed),
            },
        };
        let Some(mb) = self.mode.prompt() else { return };
        let value = match value.and_then(|v| (mb.spec().check)(&self.asking(mb), v)) {
            Ok(value) => value,
            Err(reason) => {
                // 残りの打鍵は、受け付けられた後のもの。開いたままの問いに打ち込まない
                if self.keyboard.is_running_macro() {
                    self.fail(reason.clone());
                }
                return self.notice(reason);
            }
        };
        let Some(mb) = self.close_minibuffer() else { return };
        let kind = mb.spec().source.history();
        if !kind.is_empty() && !value.is_empty() {
            let is_new = self.prompts.add(kind, value.clone());
            // マクロは何度も繰り返すので、そのたびには書かない
            if is_new && kind == COMMANDS && !self.keyboard.is_running_macro() {
                self.remember_state(RECENT_COMMANDS, json!(self.prompts.all(kind)));
            }
        }
        let Minibuffer { command, prefix, mut args, subject, .. } = mb;
        args.push(value);
        self.go_on(subject, command, prefix, args, host);
    }

    pub(crate) fn restore_prompts(&mut self, state: &Map<String, Value>) {
        let names = state.get(RECENT_COMMANDS).and_then(Value::as_array).into_iter().flatten();
        for name in names.rev().filter_map(Value::as_str) {
            self.prompts.add(COMMANDS, name.to_owned());
        }
    }

    /// 履歴をたどる。`older` なら古い方へ。
    pub(crate) fn recall(&mut self, older: bool) -> CommandResult {
        let Some(mb) = self.mode.prompt_mut() else { return Ok(()) };
        let kind = mb.spec().source.history();
        let next = match (mb.history_at, older) {
            (None, true) => 0,
            (Some(at), true) => at + 1,
            (None, false) => return Err("End of history; no next item".into()),
            (Some(0), false) => {
                mb.history_at = None;
                let unsent = std::mem::take(&mut mb.unsent);
                mb.set_input(&unsent);
                return Ok(());
            }
            (Some(at), false) => at - 1,
        };
        let item = self.prompts.get(kind, next).ok_or("Beginning of history; no preceding item")?;
        if mb.history_at.is_none() {
            mb.unsent = mb.input();
        }
        mb.set_input(item);
        mb.history_at = Some(next);
        Ok(())
    }

    /// 打ち込んだ内容が変わっていれば、候補を作り直す。
    pub(crate) fn refresh_minibuffer(&mut self) {
        let Some(mb) = self.mode.prompt() else { return };
        let version = mb.buffer.log().seq();
        if mb.completed_at == Some(version) {
            return self.preview();
        }
        let typed = mb.input();
        let source = mb.spec().source;
        let is_typed = mb.typed_at != Some(version);
        let shown = mb.selected().map(str::to_owned);
        let is_new = mb.completed_at.is_some() && !typed.is_empty();
        let (wait, waiting) = (mb.spec().pause.filter(|_| is_new), mb.pause);
        waiting.into_iter().for_each(|request| self.cancel(request));
        let pause = wait.map(|after| self.wait(after, |e, answer, host| e.paused(answer.request, host)));
        // 見せている候補に引きずられないよう、尋ね始めた所から選び直す
        self.show_origin();
        let candidates = match source {
            Source::Text(_) | Source::Char | Source::Key | Source::Choice(_) => Vec::new(),
            Source::Pick(picker) => {
                self.mode.prompt().map_or(Vec::new(), |mb| (picker.candidates)(&self.asking(mb), &typed))
            }
            Source::File => self.file_candidates(&typed),
        };
        // 候補が後から増えただけなら、選んだものを変えない
        let chosen = if is_typed { None } else { shown };
        let chosen = chosen.and_then(|value| candidates.iter().position(|c| c.value == value));
        let selected = match (source, self.mode.prompt()) {
            _ if chosen.is_some() => chosen,
            (Source::Pick(picker), Some(mb)) => (picker.select)(&self.asking(mb), &typed, &candidates),
            _ => None,
        };
        if let Some(mb) = self.mode.prompt_mut() {
            mb.selected = selected.filter(|i| *i < candidates.len());
            mb.candidates = candidates;
            mb.completed_at = Some(version);
            mb.typed_at = Some(version);
            mb.pause = pause;
        }
        self.preview();
    }

    fn file_candidates(&mut self, typed: &str) -> Vec<Candidate> {
        let (dir, name) = paths::split_name(typed);
        let Some(dir) = paths::resolve_nearby(dir, &self.base_dir(), &self.env) else {
            return Vec::new();
        };
        let Some(mb) = self.mode.prompt() else { return Vec::new() };
        if mb.listing.as_ref().is_none_or(|l| l.dir != dir) {
            if let Some(old) = mb.listing.as_ref().map(|l| l.request) {
                self.cancel(old);
            }
            let request = self.start(Task::ListDir { dir: dir.clone(), is_chosen: true }, None, Self::listed);
            if let Some(mb) = self.mode.prompt_mut() {
                mb.listing = Some(Listing { dir, request, entries: Vec::new() });
            }
            return Vec::new();
        }
        let needle = name.to_lowercase();
        let listing = mb.listing.iter().flat_map(|l| &l.entries);
        listing
            .filter(|e| e.name.to_lowercase().starts_with(&needle))
            .map(|e| {
                let end = if e.is_dir { std::path::MAIN_SEPARATOR_STR } else { "" };
                Candidate::from(format!("{}{end}", e.name))
            })
            .collect()
    }

    fn listed(&mut self, answer: Answer, _: &mut dyn Host) {
        let Reply::Entries(mut entries) = answer.reply else { return };
        entries.sort_by_key(|e| (!e.is_dir, e.name.to_lowercase()));
        if let Some(mb) = self.mode.prompt_mut()
            && let Some(listing) = mb.listing.as_mut().filter(|l| l.request == answer.request)
        {
            listing.entries = entries;
            mb.completed_at = None;
        }
    }

    /// 打つのが止まった。待っていた問いなら確定する。変換の途中なら、確定した文字が届くまで待つ。
    fn paused(&mut self, request: Request, host: &mut dyn Host) {
        let is_waiting = self.mode.prompt().is_some_and(|mb| mb.pause == Some(request));
        if !is_waiting || !self.keyboard.preedit.text.is_empty() {
            return;
        }
        // マクロでは待たないので、確定のキーとして残す
        self.keyboard.macros.record(Input::Key(Chord::plain(Key::Enter)));
        self.display.reveal = true;
        self.accept(host);
    }
}

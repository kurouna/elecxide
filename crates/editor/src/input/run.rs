//! コマンドの実行。できるかを確かめ、足りない引数を尋ね、結果を記録する。

use crate::command::{Ask, CommandResult, CommandSpec, Context, Prefix, Traits};
use crate::commands::NO_REGION;
use crate::editor::Editor;
use crate::input::dispatch::Step;
use crate::model::listing::Target;
use crate::model::refusal;
use crate::outside::host::Host;

impl Editor {
    /// 足りない引数があれば尋ね、そろっていれば実行する。
    pub(crate) fn run(
        &mut self,
        spec: &'static CommandSpec,
        prefix: Option<Prefix>,
        args: Vec<String>,
        host: &mut dyn Host,
    ) {
        self.stop_playback();
        self.go_on(self.subject_of(spec), spec, prefix, args, host);
    }

    /// カーソルのある行の行き先。
    pub(crate) fn subject(&self) -> Option<Target> {
        self.item_here().map(|item| item.target.clone())
    }

    /// 何についての頼みか。コマンドが自分で決めなければ、カーソルのある行の行き先。
    pub(crate) fn subject_of(&self, spec: &CommandSpec) -> Option<Target> {
        (spec.subject)(self).or_else(|| self.subject())
    }

    /// 始めたものを、`subject` について続ける。引数を 1 つ答えるたびに、ここへ戻る。
    pub(crate) fn go_on(
        &mut self,
        subject: Option<Target>,
        spec: &'static CommandSpec,
        prefix: Option<Prefix>,
        args: Vec<String>,
        host: &mut dyn Host,
    ) {
        if spec.traits.contains(Traits::TEXT) {
            self.windows.focus_target();
        }
        if let Err(message) = self.ready(spec, prefix) {
            return self.fail(message);
        }
        match self.fill(subject.as_ref(), spec, prefix, args) {
            Ok(args) => {
                if let Err(message) = self.perform(subject, spec, prefix, &args, host) {
                    self.fail(message);
                }
            }
            Err(args) => self.ask(subject, spec, prefix, args),
        }
    }

    /// 要らない引数を空で埋める。尋ねるものが残れば、そこまでを `Err` で返す。
    pub(crate) fn fill(
        &self,
        subject: Option<&Target>,
        spec: &'static CommandSpec,
        prefix: Option<Prefix>,
        mut args: Vec<String>,
    ) -> Result<Vec<String>, Vec<String>> {
        while let Some(arg) = spec.args.get(args.len()) {
            let number = prefix.and_then(Prefix::typed).filter(|_| arg.takes_prefix);
            let is_needed =
                || (arg.needed)(&Ask { editor: self, command: spec, prefix, args: &args, subject });
            if number.is_none() && is_needed() {
                return Err(args);
            }
            args.push(number.map(|n| n.to_string()).unwrap_or_default());
        }
        Ok(args)
    }

    /// 実行できるか。答えさせてから断らないよう、引数を尋ねる前にも確かめる。
    fn ready(&mut self, spec: &CommandSpec, prefix: Option<Prefix>) -> CommandResult {
        let doc = self.doc();
        let edits = if prefix.is_some() { Traits::EDITS | Traits::PREFIX_EDITS } else { Traits::EDITS };
        if spec.traits.intersects(edits) && doc.buffer.read_only {
            return Err(refusal::READ_ONLY.into());
        }
        if spec.traits.contains(Traits::REGION) && doc.region().is_none_or(|r| r.is_empty()) {
            return Err(NO_REGION.into());
        }
        (spec.requires)(self)
    }

    pub(crate) fn perform(
        &mut self,
        subject: Option<Target>,
        spec: &'static CommandSpec,
        prefix: Option<Prefix>,
        args: &[String],
        host: &mut dyn Host,
    ) -> CommandResult {
        self.ready(spec, prefix)?;
        let doc = self.doc();
        if !spec.traits.intersects(Traits::VERTICAL | Traits::TRANSPARENT) {
            doc.view.forget_column();
        }
        let before = spec.traits.contains(Traits::WINDOWS).then(|| self.windows.configuration());
        let previous = self.keyboard.last_command;
        let result = (spec.run)(&mut Context {
            editor: self,
            host,
            prefix,
            args,
            command: spec.name,
            previous,
            subject,
        });
        if let Some(before) = before {
            self.windows.record(before);
        }
        if !spec.traits.contains(Traits::TRANSPARENT) {
            self.keyboard.last_command = Some(spec);
            self.suggest_after(spec);
        }
        if self.doc().buffer.take_refusal() { Err(refusal::PROTECTED.into()) } else { result }
    }

    /// 失敗を知らせる。マクロの途中なら残りをやめる。
    pub(crate) fn fail(&mut self, message: String) {
        if let Some(end) = self.keyboard.steps.iter().position(|s| matches!(s, Step::MacroEnd(_))) {
            self.keyboard.steps.drain(..end);
        }
        self.notes.failure = Some(message.clone());
        self.echo(message);
    }
}

//! 設定の表から作るコマンド。

use std::sync::LazyLock;

use super::NONE;
use super::prompt::matching;
use crate::command::{Accepts, ArgSpec, CommandResult, CommandSpec, Context, NOTHING, Picker, Source};
use crate::event::{Effect, Store};
use crate::setting::{SETTINGS, Setting};

/// `set-` `get-` と切り替え。同じ名前のコマンドがほかにあれば、そちらを使う。
pub(super) static COMMANDS: LazyLock<Vec<CommandSpec>> = LazyLock::new(|| {
    let named = |prefix: &str, name: &str| -> &'static str { format!("{prefix}{name}").leak() };
    let mut commands = Vec::new();
    for s in SETTINGS {
        let set = CommandSpec::new(named("set-", s.name), named("Set ", s.doc), NONE, set).args(VALUE);
        let get = CommandSpec::new(named("get-", s.name), named("Show ", s.doc), NONE, get);
        commands.extend([set, get]);
        commands.extend(s.toggles.iter().map(|t| CommandSpec::new(t, named("Toggle ", s.doc), NONE, toggle)));
    }
    commands
});

const VALUE: &[ArgSpec] = &[ArgSpec::new(
    Source::Pick(&Picker {
        history: "",
        candidates: |ask, typed| match Setting::of_command(ask.command.name) {
            Some(s) if s.is_flag() => matching(["on", "off"], typed),
            _ => Vec::new(),
        },
        accepts: Accepts::Anything,
        select: NOTHING,
    }),
    |ask| {
        let Some(s) = Setting::of_command(ask.command.name) else { return String::new() };
        let choices = if s.is_flag() { " (on/off)" } else { "" };
        format!("{}{choices} (default {}): ", s.label, s.show(&s.get(&ask.editor.options)))
    },
)
.check(|ask, typed| {
    let s = Setting::of_command(ask.command.name).ok_or("No such setting")?;
    // 何も打たなければ今のまま
    let value = if typed.is_empty() { s.get(&ask.editor.options) } else { s.parse(&typed)? };
    Ok(s.show(&value))
})];

fn setting(c: &Context<'_>) -> Result<&'static Setting, String> {
    Setting::of_command(c.command).ok_or("No such setting".into())
}

fn set(c: &mut Context<'_>) -> CommandResult {
    let s = setting(c)?;
    let value = s.parse(c.arg(0))?;
    let shown = s.show(&value);
    c.editor.change_setting(s, value);
    c.echo(if s.is_flag() { format!("{}: {shown}", s.label) } else { format!("{} set to {shown}", s.label) });
    Ok(())
}

fn get(c: &mut Context<'_>) -> CommandResult {
    let s = setting(c)?;
    let value = s.show(&s.get(&c.editor.options));
    c.echo(format!("{}: {value}", s.label));
    Ok(())
}

fn toggle(c: &mut Context<'_>) -> CommandResult {
    let s = setting(c)?;
    let on = s.get(&c.editor.options) != true;
    c.editor.change_setting(s, on.into());
    c.echo(format!("{} {}", c.command, if on { "enabled" } else { "disabled" }));
    Ok(())
}

impl crate::editor::Editor {
    /// 設定を変え、次回も使うように書き残す。
    pub(super) fn change_setting(&mut self, setting: &Setting, value: serde_json::Value) {
        let mut options = self.options.clone();
        if setting.set(&mut options, &value).is_some() {
            self.set_options(options);
            self.effects.push(Effect::Remember { store: Store::Settings, key: setting.key, value });
        }
    }
}

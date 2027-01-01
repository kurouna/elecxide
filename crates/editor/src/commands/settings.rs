//! 設定の表から作るコマンド。

use std::sync::LazyLock;

use constants::files::{COLOR_CONFIG, CONFIG, KEYBINDS};
use serde_json::Value;
use settings::{Setting, Settings};

use crate::command::{
    Accepts, ArgSpec, Ask, Candidate, CommandResult, CommandSpec, Context, Picker, Prefix, Source,
};
use crate::commands::NONE;
use crate::commands::prompt::matching;
use crate::outside::files::{OpenPlan, OpenUse, Pane};

/// `config.json` の名前。
const THEME: &str = "theme";
const CRT: &str = "crtEffect";

/// 選べる値の 1 つに替えるコマンドの、名前と行き先。
static SHORTCUTS: LazyLock<Vec<(&'static str, &'static Setting, &'static str)>> = LazyLock::new(|| {
    let of = |s: &'static Setting| {
        let named = move |choice| Some((&*s.shortcut(choice)?.leak(), s, choice));
        s.choices().into_iter().filter_map(named)
    };
    Setting::all().flat_map(of).collect()
});

/// `set-` `get-` と切り替え、配色ごとのコマンド。同じ名前のコマンドがほかにあれば、そちらを使う。
pub(super) static COMMANDS: LazyLock<Vec<CommandSpec>> = LazyLock::new(|| {
    let named = |prefix: &str, name: &str| -> &'static str { format!("{prefix}{name}").leak() };
    let mut commands = vec![
        CommandSpec::new("default-theme", "Go back to the standard color theme", NONE, default_theme),
        CommandSpec::new("show-config", "Open the settings file", NONE, |c| open(c, CONFIG)),
        CommandSpec::new("show-color-config", "Open the file of your own theme colors", NONE, |c| {
            open(c, COLOR_CONFIG)
        }),
        CommandSpec::new("show-keybinds-config", "Open the file of your own key bindings", NONE, |c| {
            open(c, KEYBINDS)
        }),
        CommandSpec::new("crt-effect-mode", "Toggle the CRT screen effect", NONE, toggle_crt),
    ];
    for s in Setting::all() {
        let set = CommandSpec::new(named("set-", s.command), named("Set ", s.doc), NONE, set)
            .args(if s.takes_words() { WORDS } else { VALUE });
        let get = CommandSpec::new(named("get-", s.command), named("Show ", s.doc), NONE, get);
        commands.extend([set, get]);
        commands.extend(s.toggles.iter().map(|t| CommandSpec::new(t, named("Toggle ", s.doc), NONE, toggle)));
    }
    commands.extend(SHORTCUTS.iter().map(|(name, s, choice)| {
        CommandSpec::new(name, format!("Set {} to {choice}", s.doc).leak(), NONE, choose)
    }));
    commands
});

/// 決まったものか数で答える設定。
const VALUE: &[ArgSpec] = &[ANSWER.latin()];

/// 名前やパスを書く設定。
const WORDS: &[ArgSpec] = &[ANSWER];

const ANSWER: ArgSpec = ArgSpec::new(
    Source::Pick(&Picker { history: "", candidates, accepts: Accepts::Anything, select }),
    |ask| {
        let Some(s) = Setting::of_command(ask.command.name) else { return String::new() };
        let choices = if s.is_flag() { " (on/off)" } else { "" };
        format!("{}{choices} (default {}): ", s.label, current(ask, s))
    },
)
.check(|ask, typed| {
    let s = Setting::of_command(ask.command.name).ok_or("No such setting")?;
    // 何も打たなければ今のまま
    if typed.is_empty() { Ok(current(ask, s)) } else { s.parse(&typed).map(|value| s.show(&value)) }
})
.preview(|e, value| {
    let setting = e.mode.prompt().and_then(|mb| Setting::of_command(mb.command.name));
    if let Some((s, value)) = setting.and_then(|s| Some((s, s.parse(value).ok()?))) {
        let number = e.mode.prompt().and_then(|mb| mb.prefix);
        e.try_settings(&together(s, value, number));
    }
});

fn current(ask: &Ask<'_>, setting: &Setting) -> String {
    setting.show(&setting.get(ask.editor.settings()))
}

fn candidates(ask: &Ask<'_>, typed: &str) -> Vec<Candidate> {
    match Setting::of_command(ask.command.name) {
        Some(s) => matching(s.choices().into_iter().chain(s.suggestions().iter().copied()), typed),
        None => Vec::new(),
    }
}

/// 決まったものから選ぶなら、打つまでは今の値、打てば先頭を選んでおく。自由に書けるものは、打ったものを替えない。
fn select(ask: &Ask<'_>, typed: &str, candidates: &[Candidate]) -> Option<usize> {
    let s = Setting::of_command(ask.command.name)?;
    if s.is_flag() || s.choices().is_empty() {
        return None;
    }
    if typed.is_empty() { candidates.iter().position(|c| c.value == current(ask, s)) } else { Some(0) }
}

/// 設定のフォルダのファイルを開く。まだ無ければ、保存したときにできる。
fn open(c: &mut Context<'_>, name: &str) -> CommandResult {
    let path = c.editor.env.config_dir.join(name);
    c.editor.start_opening(OpenPlan {
        path,
        usage: OpenUse::Visit { read_only: false, pane: Pane::Here, spot: None },
    });
    Ok(())
}

/// 選んだ値と、前置引数で一緒に決まる値。`C-u 2` を付けてエレニャンを選べば、猫の種類も決まる。
fn together(s: &'static Setting, value: Value, prefix: Option<Prefix>) -> Vec<(&'static Setting, Value)> {
    let other = prefix.and_then(|prefix| s.numbered(&value, prefix.value()));
    std::iter::once((s, value)).chain(other).collect()
}

fn setting(c: &Context<'_>) -> Result<&'static Setting, String> {
    Setting::of_command(c.command).ok_or("No such setting".into())
}

fn set(c: &mut Context<'_>) -> CommandResult {
    let s = setting(c)?;
    let value = s.parse(c.arg(0))?;
    let shown = s.show(&value);
    c.editor.change_settings(together(s, value, c.prefix));
    c.echo(if s.is_flag() { format!("{}: {shown}", s.label) } else { format!("{} set to {shown}", s.label) });
    Ok(())
}

fn get(c: &mut Context<'_>) -> CommandResult {
    let s = setting(c)?;
    let value = s.show(&s.get(c.editor.settings()));
    c.echo(format!("{}: {value}", s.label));
    Ok(())
}

fn toggle(c: &mut Context<'_>) -> CommandResult {
    let s = setting(c)?;
    let on = s.get(c.editor.settings()) != true;
    c.editor.change_setting(s, on.into());
    c.echo(format!("{} {}", c.command, if on { "enabled" } else { "disabled" }));
    Ok(())
}

fn choose(c: &mut Context<'_>) -> CommandResult {
    let (_, s, choice) = SHORTCUTS.iter().find(|(name, ..)| *name == c.command).ok_or("No such setting")?;
    change(c, s, choice);
    Ok(())
}

fn default_theme(c: &mut Context<'_>) -> CommandResult {
    change(c, Setting::find(THEME).ok_or("No such setting")?, &Settings::default().theme);
    Ok(())
}

fn change(c: &mut Context<'_>, s: &'static Setting, value: &str) {
    c.echo(format!("{} set to {value}", s.label));
    c.editor.change_settings(together(s, value.into(), c.prefix));
}

/// 今の見た目を逆にする。
fn toggle_crt(c: &mut Context<'_>) -> CommandResult {
    let settings = c.editor.settings();
    let value = if settings.shows_crt(&settings.theme()) { "off" } else { "on" };
    change(c, Setting::find(CRT).ok_or("No such setting")?, value);
    Ok(())
}

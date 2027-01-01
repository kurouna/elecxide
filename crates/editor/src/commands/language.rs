//! バッファの言語を選ぶコマンド。

use crate::command::{Accepts, ArgSpec, CommandResult, CommandSpec, Context, NOTHING, Picker, Source};
use crate::commands::{TEXT, prompt};
use crate::model::language::{LANGUAGES, Language};

pub(super) const COMMANDS: &[CommandSpec] =
    &[CommandSpec::new("set-highlight-mode", "Set the mode of this buffer", TEXT, |c| {
        set_mode(c, Language::all().iter().find(|l| l.name == c.arg(0)))
    })
    .args(&[ArgSpec::new(MODE, |_| "Mode: ".into()).latin()])];

const MODE: Source = Source::Pick(&Picker {
    history: "",
    candidates: |_, typed| prompt::matching(Language::all().iter().map(|l| l.name), typed),
    accepts: Accepts::One,
    select: NOTHING,
});

fn set_mode(c: &mut Context<'_>, language: Option<&'static Language>) -> CommandResult {
    let language = language.ok_or("[No match]")?;
    c.doc().buffer.set_language(language);
    c.echo(format!("Mode: {}", language.name));
    Ok(())
}

const fn count_modes() -> usize {
    let (mut n, mut i) = (0, 0);
    while i < LANGUAGES.len() {
        n += LANGUAGES[i].modes.len();
        i += 1;
    }
    n
}

/// `python-mode` のような、モードの名前のコマンド。言語の表から作るので、言語を足せばコマンドも増える。
pub(super) const MODES: &[CommandSpec] = &{
    const FIRST: CommandSpec =
        CommandSpec::new("", "Highlight and comment this buffer in that language", TEXT, |c| {
            set_mode(c, Language::all().iter().find(|l| l.modes.contains(&c.command)))
        });
    let mut all = [FIRST; count_modes()];
    let (mut n, mut i) = (0, 0);
    while i < LANGUAGES.len() {
        let mut j = 0;
        while j < LANGUAGES[i].modes.len() {
            all[n].name = LANGUAGES[i].modes[j];
            (n, j) = (n + 1, j + 1);
        }
        i += 1;
    }
    all
};

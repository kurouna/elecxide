//! コマンドの一覧。

use constants::listing::{APROPOS_KEY_COLUMNS, APROPOS_NAME_COLUMNS};
use style::Face;
use text::display_width;

use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Traits};
use crate::commands::NONE;
use crate::commands::lists::listing::LISTS;
use crate::commands::prompt;
use crate::editor::Editor;
use crate::input::keymap::Layer;
use crate::model::listing::{Page, Target};

pub(in crate::commands) const LAYER: Layer = Layer("apropos");

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("apropos-command", "List the commands matching some words", LISTS, |c| {
        let query = c.arg(0).to_owned();
        list(c, "*Apropos*", &query)
    })
    .args(&[prompt::recalled("apropos", |_| "Apropos command: ".into())]),
    CommandSpec::new("command-list", "List all commands", LISTS, |c| list(c, "*Commands*", "")),
    CommandSpec::new("where-is", "Show the keys that run a command", NONE, |c| {
        let name = c.arg(0).to_owned();
        let keys = c.editor.keys_of(&name);
        c.echo(match &keys[..] {
            [] => format!("{name} is not on any key"),
            keys => format!("{name} is on {}", keys.join(", ")),
        });
        Ok(())
    })
    .args(&[ArgSpec::new(prompt::COMMAND, |_| "Where is command: ".into()).latin()]),
];

impl Editor {
    fn keys_of(&self, command: &str) -> Vec<String> {
        self.keyboard.keymaps.layer(Layer::GLOBAL).keys_of(command)
    }
}

/// 名前か説明に、すべての語を含むコマンド。名前の頭に合うもの、名前に合うもの、説明に合うものの順。
fn list(c: &mut Context<'_>, title: &str, query: &str) -> CommandResult {
    let query = query.trim();
    let needle = query.to_lowercase();
    let words: Vec<&str> = needle.split_whitespace().collect();
    let mut found: Vec<_> = c
        .editor
        .catalog
        .iter()
        .filter(|s| !s.traits.contains(Traits::INTERNAL))
        .filter_map(|s| {
            let doc = c.editor.catalog.doc(s);
            let everything = format!("{} {}", s.name, doc.to_lowercase());
            let rank = match words.first() {
                _ if !words.iter().all(|w| everything.contains(w)) => return None,
                Some(first) if !words.iter().all(|w| s.name.contains(w)) => 2 + usize::from(first.is_empty()),
                Some(first) if !s.name.starts_with(first) => 1,
                _ => 0,
            };
            let keys = c.editor.keys_of(s.name);
            Some((rank, s, doc.to_owned(), if keys.is_empty() { "M-x".into() } else { keys.join(", ") }))
        })
        .collect();
    if found.is_empty() {
        return Err(format!("No command matches \"{query}\""));
    }
    found.sort_by_key(|(rank, s, ..)| (*rank, s.name));

    let widest = |max: usize, widths: &mut dyn Iterator<Item = usize>| widths.max().unwrap_or(0).min(max);
    let key_width = widest(APROPOS_KEY_COLUMNS, &mut found.iter().map(|(.., k)| display_width(k, 1)));
    let name_width = widest(APROPOS_NAME_COLUMNS, &mut found.iter().map(|(_, s, ..)| s.name.len()));
    let buffer = c.editor.source_buffer();
    let mut page = Page::default();
    for (_, s, doc, keys) in &found {
        let line = format!("{keys:key_width$}  {:name_width$}  {doc}", s.name);
        let at = line.len() - doc.len() - 2 - s.name.len().max(name_width);
        let spans = [(0..keys.len(), Face::Keyword), (at..at + s.name.len(), Face::Function)];
        page.line(&line, spans, Some(Target::Command { name: s.name, buffer }));
    }
    let count = if found.len() == 1 { "1 command".into() } else { format!("{} commands", found.len()) };
    c.echo(if query.is_empty() { count } else { format!("{count} matching \"{query}\"") });
    c.editor.show_listing(title, LAYER, page);
    Ok(())
}

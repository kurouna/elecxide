//! フォルダのプラグインを読み、そのコマンドを足す。

use std::sync::Arc;

use constants::plugin::MAX_ECHO;
use plugin::{Found, Order, Program};

use super::report::Entry;
use super::run;
use crate::command::{CommandSpec, Traits};
use crate::editor::Editor;
use crate::event::{Reply, Task};
use crate::outside::jobs::Answer;

/// 読み終わったときに知らせること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Telling {
    /// 使えなかったものだけ。
    Problems,
    /// いくつ読んだかも。
    Count,
    /// ファイルごとの結果をバッファに。
    Report,
}

impl Editor {
    /// 読み直す。読み終わるまでは、前のコマンドが使える。
    pub(super) fn load_plugins(&mut self, telling: Telling) {
        if let Some((old, _)) = self.features.plugins.loading.take() {
            self.cancel(old);
        }
        let task = Task::Plugin(Order::Load { dir: self.plugins_dir() });
        let request = self.start(task, None, |e, answer, _| e.plugins_loaded(answer));
        self.features.plugins.loading = Some((request, telling));
    }

    pub(super) fn unload_plugins(&mut self) {
        if let Some((request, _)) = self.features.plugins.loading.take() {
            self.cancel(request);
        }
        self.quit_plugins();
        self.replace_plugins(Vec::new());
    }

    fn plugins_loaded(&mut self, answer: Answer) {
        let found = match answer.reply {
            Reply::Plugin(plugin::Answer::Loaded(found)) => found,
            Reply::Ended(Err(reason)) => Err(reason),
            _ => return,
        };
        let Some((_, telling)) = self.features.plugins.loading.take() else { return };
        let (entries, failure) = match found {
            Ok(found) => (self.replace_plugins(found), None),
            Err(reason) => (self.replace_plugins(Vec::new()), Some(reason)),
        };
        let mut problems: Vec<String> = failure.iter().cloned().collect();
        problems.extend(entries.iter().flat_map(Entry::problems));
        problems.extend(self.keyboard.keymaps.unknown());
        if telling != Telling::Problems || !problems.is_empty() {
            self.echo(summary(&entries, &problems));
        }
        if telling == Telling::Report {
            self.report_plugins(&entries, failure.as_deref());
        }
    }

    /// 足していたコマンドをすべて外し、読めたもののコマンドを足す。組み込みのコマンドは置き換えない。
    fn replace_plugins(&mut self, found: Vec<Found>) -> Vec<Entry> {
        self.catalog.remove_added();
        self.features.plugins.added.clear();
        let entries = found.into_iter().map(|found| self.add_plugin(found)).collect();
        let catalog = &self.catalog;
        self.keyboard.keymaps.bind_waiting(|name| catalog.get(name).is_some());
        entries
    }

    fn add_plugin(&mut self, Found { file, plugin }: Found) -> Entry {
        let result = plugin.map(|(manifest, program)| {
            let title = [manifest.name, manifest.version].join(" ").trim().to_owned();
            let add = |command: plugin::Command| {
                let is_added = self.add_command(&command, &program);
                (command, is_added)
            };
            (title, manifest.commands.into_iter().map(add).collect())
        });
        Entry { file, result }
    }

    fn add_command(&mut self, command: &plugin::Command, program: &Arc<dyn Program>) -> Result<(), String> {
        let doc = format!("[plugin] {}", command.description);
        let make = |name| CommandSpec::new(name, "A command of a plugin", Traits::EDITS, run::run);
        let name = self.catalog.add(&command.name, doc.trim_end().to_owned(), make)?;
        self.features.plugins.added.insert(name, program.clone());
        Ok(())
    }
}

/// `2 plugins loaded — 1 issue: …`
fn summary(entries: &[Entry], problems: &[String]) -> String {
    let count = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let loaded = count(entries.iter().filter(|e| e.is_loaded()).count(), "plugin");
    if problems.is_empty() {
        return format!("{loaded} loaded");
    }
    let said = format!("{loaded} loaded — {}: {}", count(problems.len(), "issue"), problems.join("; "));
    // 誤りは何行にもなる。全文は一覧で読める
    let said = said.lines().map(str::trim).collect::<Vec<_>>().join(" ");
    if said.chars().count() <= MAX_ECHO {
        return said;
    }
    said.chars().take(MAX_ECHO).chain("… (M-x debug-plugins)".chars()).collect()
}

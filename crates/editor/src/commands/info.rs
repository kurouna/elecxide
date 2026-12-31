//! このエディタ自身のことを知らせる: 版、動いている時間、ライセンス。

use std::time::Duration;

use constants::ui::WINDOW_TITLE;
use constants::{VERSION, license::NOTICES};

use super::NONE;
use crate::command::{CommandResult, CommandSpec, Context};
use crate::editor::Editor;
use crate::event::{Reply, Task};

const LICENSE: &str = include_str!("../../../../LICENSE");
const PAGE: &str = "*License*";

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("version", "Show the version", NONE, |c| {
        c.echo(format!("{WINDOW_TITLE} {VERSION}"));
        Ok(())
    }),
    CommandSpec::new("elecxide-uptime", "Show how long the editor has been running", NONE, uptime),
    CommandSpec::new("emacs-uptime", "Show how long the editor has been running", NONE, uptime),
    CommandSpec::new("license", "Show the license of the editor and of what it contains", NONE, license),
];

fn uptime(c: &mut Context<'_>) -> CommandResult {
    c.echo(spell(c.host.uptime()));
    Ok(())
}

/// Emacs と同じ形。頭の 0 は省き、秒はいつも書く。1 年は 365 日。
fn spell(time: Duration) -> String {
    const UNITS: [(&str, u64); 5] = [
        ("year", 365 * 24 * 60 * 60),
        ("day", 24 * 60 * 60),
        ("hour", 60 * 60),
        ("minute", 60),
        ("second", 1),
    ];
    let mut rest = time.as_secs();
    let mut parts = Vec::new();
    for (name, seconds) in UNITS {
        let count = rest / seconds;
        rest %= seconds;
        if count > 0 || !parts.is_empty() || seconds == 1 {
            parts.push(format!("{count} {name}{}", if count == 1 { "" } else { "s" }));
        }
    }
    parts.join(", ")
}

/// 使っているものの表記は長いので、実行ファイルには入れず、見るときに読む。
fn license(c: &mut Context<'_>) -> CommandResult {
    let Some(path) = c.editor.env.notices.clone() else {
        c.editor
            .show_license(&format!("{NOTICES} is missing: it lists the software that elecxide contains."));
        return Ok(());
    };
    c.editor.start(Task::Load { path }, None, |e, answer, _| {
        if let Reply::Loaded(result) = answer.reply {
            let notices = result.map(|file| file.content);
            e.show_license(&notices.unwrap_or_else(|_| format!("{NOTICES} cannot be read.")));
        }
    });
    Ok(())
}

impl Editor {
    fn show_license(&mut self, notices: &str) {
        self.show_output(PAGE, "Text", format!("{LICENSE}\n{notices}"));
    }
}

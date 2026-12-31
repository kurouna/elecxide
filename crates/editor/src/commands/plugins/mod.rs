//! プラグインの足したコマンド。何で書かれ、どう動くかは知らず、読むのも動かすのも裏に頼む。

mod load;
mod report;
mod run;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use plugin::{Order, Program};
use settings::Setting;

use self::load::Telling;
use self::run::Run;
use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::NONE;
use crate::commands::lists::listing::LISTS;
use crate::editor::Editor;
use crate::event::{Effect, Reply, Request, Task};
use crate::model::buffer::BufferId;

#[derive(Debug, Default)]
pub(crate) struct Plugins {
    /// 前に見たときの設定。まだ見ていなければ `None`。
    is_on: Option<bool>,
    loading: Option<(Request, Telling)>,
    /// 足したコマンドと、それを動かすもの。手放せば、使っていたメモリはすべて返る。
    added: BTreeMap<&'static str, Arc<dyn Program>>,
    /// 動いているもの。1 度に 1 つ。使えるメモリの上限は 1 回ごとなので、重ねると PC のメモリを使い切れる。
    /// 読み直しと、やめたばかりの前のものだけは、短い間重なることがある。
    run: Option<Run>,
}

impl Plugins {
    pub fn forget(&mut self, id: BufferId) {
        self.run.take_if(|run| run.buffer == id);
    }
}

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("reload-plugins", "Read the plugins folder again", NONE, |c| {
        if !c.editor.has_plugins() {
            return Err("Plugins are disabled (M-x enable-plugins)".into());
        }
        c.editor.load_plugins(Telling::Count);
        Ok(())
    }),
    CommandSpec::new("debug-plugins", "Read the plugins again and show how each file went", LISTS, |c| {
        if c.editor.has_plugins() {
            // 読むのは裏なので、先に一覧へ移る。終わったときに移ると、打っている途中の人の行き先が変わる
            c.editor.report_reading();
            c.editor.load_plugins(Telling::Report);
        } else {
            c.editor.report_disabled();
        }
        Ok(())
    }),
    CommandSpec::new("open-plugins-folder", "Open the plugins folder in the file manager", NONE, |c| {
        let task = Task::Plugin(Order::Locate { dir: c.editor.plugins_dir() });
        c.editor.start(task, None, |e, answer, _| match answer.reply {
            Reply::Plugin(plugin::Answer::Located(Ok(path))) => e.effects.push(Effect::Reveal(path)),
            Reply::Plugin(plugin::Answer::Located(Err(reason))) | Reply::Ended(Err(reason)) => e.echo(reason),
            _ => {}
        });
        Ok(())
    }),
    CommandSpec::new("enable-plugins", "Let the plugins in the plugins folder add commands", NONE, |c| {
        if c.editor.has_plugins() {
            c.editor.load_plugins(Telling::Count);
        }
        turn(c, true)
    }),
    CommandSpec::new("disable-plugins", "Remove the commands of the plugins", NONE, |c| turn(c, false)),
];

fn turn(c: &mut Context<'_>, is_on: bool) -> CommandResult {
    let setting = Setting::find("enablePlugins").ok_or("No such setting")?;
    c.editor.change_setting(setting, is_on.into());
    c.echo(if is_on { "Plugins enabled" } else { "Plugins disabled" });
    Ok(())
}

impl Editor {
    fn plugins_dir(&self) -> PathBuf {
        self.env.config_dir.join("plugins")
    }

    /// 決めてある設定。ミニバッファで試しに見せている値では動かさない。
    fn has_plugins(&self) -> bool {
        self.configured().enable_plugins
    }

    /// 設定に合わせて、読むか、手放す。無効なら、始めから何も起こさない。
    pub(crate) fn keep_plugins(&mut self) {
        let is_on = self.has_plugins();
        match (self.features.plugins.is_on.replace(is_on), is_on) {
            // 起動したときは、うまくいったことまでは知らせない
            (None, true) => self.load_plugins(Telling::Problems),
            (Some(false), true) => self.load_plugins(Telling::Count),
            (Some(true), false) => self.unload_plugins(),
            _ => {}
        }
    }
}

//! どのエージェントを、どこで起こすか。使う人に尋ねてから起こすので、尋ねたとおりのものを起こす。

use std::path::PathBuf;

use ::agent::{Connection, PRESETS};
use serde_json::json;
use settings::{Setting, Settings};

use super::{NEW, SEND, TOGGLE};
use crate::command::{ArgSpec, Ask, CommandResult, Context};
use crate::commands::prompt::yes_or_no;
use crate::editor::Editor;
use crate::environment::paths;
use crate::model::listing::{Target, Thing};

const REFUSED: &str = "Not allowed: the agent was not started";

/// 起こすもの。尋ね始めるときに決めて、答えるまで持ち運ぶ。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Launch {
    pub name: String,
    pub connection: Connection,
    /// 仕事をさせるフォルダ。
    pub dir: PathBuf,
}

impl Thing for Launch {}

/// 初めてのフォルダなら、触らせてよいか尋ねる。始めないのなら尋ねない。
pub(super) const TRUST: ArgSpec = yes_or_no(|ask| {
    let name = of_ask(ask).map(|launch| launch.name).unwrap_or_default();
    format!("Let {name} read, change and run things in this folder? (y or n) ")
})
.details(|ask| {
    let about = |launch: Launch| {
        vec![
            format!("Folder:   {}", launch.dir.display()),
            format!("Command:  {}", ::agent::visible(launch.connection.about())),
        ]
    };
    of_ask(ask).map(about).unwrap_or_default()
})
.needed(|ask| starts(ask) && of_ask(ask).is_ok_and(|launch| !ask.editor.trusts_launch(&launch)));

/// このコマンドで、エージェントを起こすことになるか。
fn starts(ask: &Ask<'_>) -> bool {
    let e = ask.editor;
    match ask.command.name {
        TOGGLE => e.opening_starts_agent(),
        SEND => !e.is_agent_running() && !e.composed().trim().is_empty(),
        _ => true,
    }
}

fn of_ask(ask: &Ask<'_>) -> Result<Launch, String> {
    ask.editor.launch_for(ask.subject, ask.command.name)
}

/// 何を起こすことについての頼みか。
pub(super) fn subject(editor: &Editor, command: &str) -> Option<Target> {
    editor.launch(command == NEW).ok().map(Target::own)
}

/// 起こしてよいことを確かめ、起こすものを返す。信頼すると答えたら、覚える。
pub(super) fn trusted(c: &mut Context<'_>) -> Result<Launch, String> {
    let launch = c.editor.launch_for(c.subject.as_ref(), c.command)?;
    if !c.editor.trusts_launch(&launch) {
        if c.arg(0) != "y" {
            return Err(REFUSED.into());
        }
        c.editor.trust_launch(&launch)?;
    }
    Ok(launch)
}

/// 名前と、つなぎ方。使う人が足したものが先。
pub(super) fn connections(settings: &Settings) -> Vec<(&str, Connection)> {
    let own = settings.agents.iter().map(|(name, line)| {
        let connection = Connection::Acp { line: line.clone().into() };
        (name.as_str(), connection)
    });
    let is_own = |name: &str| settings.agents.keys().any(|own| own.eq_ignore_ascii_case(name));
    let known = PRESETS.iter().filter(|p| !is_own(p.name));
    own.chain(known.map(|p| (p.name, p.connection.clone()))).collect()
}

impl Editor {
    /// 仕事をさせるフォルダ。動いているか、話した跡があれば、そのフォルダのまま。でなければ、本文のファイルのプロジェクト。
    pub(super) fn agent_dir(&self, is_new: bool) -> PathBuf {
        let kept = self.features.agent.as_ref().filter(|_| !is_new);
        if let Some(agent) = kept.filter(|_| self.is_agent_running() || !self.is_agent_fresh()) {
            return agent.talk.root.clone();
        }
        let dir = self.dir_shown();
        self.projects.get(dir).map_or(dir, |project| &project.root).to_owned()
    }

    fn launch(&self, is_new: bool) -> Result<Launch, String> {
        let wanted = &self.settings().agent;
        let mut all = connections(self.settings());
        // 書いたとおりの名前があれば、それ
        let exact = all.iter().position(|(name, _)| name == wanted);
        let at = exact.or_else(|| all.iter().position(|(name, _)| name.eq_ignore_ascii_case(wanted)));
        let (name, connection) = at
            .map(|at| all.swap_remove(at))
            .ok_or_else(|| format!("No agent is called {wanted}: choose one with M-x agent-select"))?;
        let dir = self.agent_dir(is_new);
        if paths::is_network(&dir) {
            return Err("Agents do not work in network folders".into());
        }
        // 調べ終わる前に決めると、プロジェクトの中の 1 つのフォルダで働かせてしまう
        if dir == self.dir_shown() && self.projects.get(&dir).is_none() {
            return Err("Still looking at this folder: try again".into());
        }
        Ok(Launch { name: name.into(), connection, dir })
    }

    /// 尋ねたときに決めたもの。尋ねていなければ、今のもの。
    fn launch_for(&self, subject: Option<&Target>, command: &str) -> Result<Launch, String> {
        let asked = subject.and_then(Target::get::<Launch>);
        asked.map_or_else(|| self.launch(command == NEW), |launch| Ok(launch.clone()))
    }

    fn trusts_launch(&self, launch: &Launch) -> bool {
        self.settings().agent_folders.iter().any(|t| paths::same_file(t, &launch.dir, &self.env))
    }

    fn trust_launch(&mut self, launch: &Launch) -> CommandResult {
        let setting = Setting::find("agentTrustedFolders").ok_or("No such setting")?;
        let known: Vec<_> = self.settings().agent_folders.iter().chain([&launch.dir]).collect();
        let known = json!(known);
        self.change_setting(setting, known);
        Ok(())
    }
}

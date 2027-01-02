//! どのエージェントを、どこで起こすか。使う人に尋ねてから起こすので、尋ねたとおりのものを起こす。

use std::path::{Path, PathBuf};

use ::agent::{Connection, PRESETS};
use serde_json::json;
use settings::{Setting, Settings};

use super::choose::labelled;
use super::conversation::Conversation;
use super::{NEW, NOT_RUNNING, RESUME, SEND, TOGGLE};
use crate::command::{Accepts, ArgSpec, Ask, CommandResult, Context, Picker, Source};
use crate::commands::prompt::yes_or_no;
use crate::editor::Editor;
use crate::environment::paths;
use crate::model::listing::{Target, Thing};

pub(super) const REFUSED: &str = "Not allowed: the agent was not started";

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
            format!("Folder:   {}", ::agent::visible(&paths::abbreviate(&launch.dir, &ask.editor.env))),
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
        // `C-u` なら、フォルダを選んでから、それについて尋ねる
        _ => ask.prefix.is_none(),
    }
}

/// 仕事をさせるフォルダを選ぶ。
pub(super) const FOLDER: ArgSpec = ArgSpec::new(
    Source::Pick(&Picker {
        history: "",
        candidates: |ask, typed| {
            let e = ask.editor;
            let named = |dir: PathBuf| (dir.to_string_lossy().into_owned(), paths::abbreviate(&dir, &e.env));
            let all: Vec<_> = e.agent_folders().into_iter().map(named).collect();
            labelled(all.iter().map(|(dir, name)| (&**dir, name.clone())), typed)
        },
        accepts: Accepts::One,
        select: |_, _, all| (!all.is_empty()).then_some(0),
    }),
    |_| "Work in folder: ".into(),
)
.needed(|ask| ask.prefix.is_some());

fn of_ask(ask: &Ask<'_>) -> Result<Launch, String> {
    ask.editor.launch_for(ask.subject, ask.command.name)
}

/// 何を起こすことについての頼みか。
pub(super) fn subject(editor: &Editor, command: &str) -> Option<Target> {
    editor.launch(command).ok().map(Target::own)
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

/// 選んだフォルダについて、初めから頼み直す。信頼も、そこについて尋ねる。
pub(super) fn ask_about(c: &mut Context<'_>, dir: &str) -> CommandResult {
    let about = Target::own(c.editor.launch_chosen(dir)?);
    let spec = c.editor.commands().get(c.command).ok_or(NOT_RUNNING)?;
    c.editor.go_on(Some(about), spec, None, Vec::new(), c.host);
    Ok(())
}

/// 名前と、つなぎ方。使う人が足したものが先。
pub(super) fn connections(settings: &Settings) -> Vec<(&str, Connection)> {
    let own = settings.agents.iter().map(|(name, line)| {
        let connection = Connection::of_line(line);
        (name.as_str(), connection)
    });
    let is_own = |name: &str| settings.agents.keys().any(|own| own.eq_ignore_ascii_case(name));
    let known = PRESETS.iter().filter(|p| !is_own(p.name));
    own.chain(known.map(|p| (p.name, p.connection.clone()))).collect()
}

impl Editor {
    /// ほかの PC に名乗らせない。
    fn usable(&self, dir: &Path) -> Result<PathBuf, String> {
        if !paths::is_network(dir) {
            return Ok(dir.to_owned());
        }
        // 選べるものが無いのに、選ぶキーを勧めない
        let project = self.projects.get(self.dir_shown()).map(|project| &*project.root);
        let has_local = self.added_folders().chain(project).any(|dir| !paths::is_network(dir));
        let how = if has_local {
            "C-u before the key chooses another folder"
        } else {
            "add a local one with M-x add-folder-to-workspace first"
        };
        Err(format!("Agents do not work in network folders: {how}"))
    }

    /// 始め直すまで留めるフォルダ。起こしたことがあるか、依頼に名前を足してあるとき。
    fn kept_dir(&self) -> Option<&Path> {
        let agent = self.features.agent.current()?;
        // 依頼は undo で戻せるので、消えたかどうかを覚えずに、そのつど見る
        let named = || agent.named_in.as_deref().filter(|_| self.names_added_file());
        agent.dir().or_else(named)
    }

    /// 仕事をさせるフォルダ。1 度決めたら、始め直すまで変えない。
    pub(super) fn agent_dir(&self) -> Result<PathBuf, String> {
        self.kept_dir().map_or_else(|| self.dir_to_start_in(), |dir| Ok(dir.to_owned()))
    }

    /// 新しく始めるときのフォルダ。ワークスペースのフォルダのうち、見ているものの入っている、いちばん内側のもの。どれにも入っていなければ、初めのもの。
    /// ワークスペースが空なら、本文のファイルのプロジェクトで、調べ終わる前に決めると、中の 1 つのフォルダで働かせてしまう。
    fn dir_to_start_in(&self) -> Result<PathBuf, String> {
        let here = self.buffers[self.windows.target_view().buffer].dir();
        let holds = |dir: &&Path| here.is_some_and(|here| paths::below(here, dir, &self.env).is_some());
        let inner = self.added_folders().filter(holds).max_by_key(|dir| dir.components().count());
        if let Some(dir) = inner.or_else(|| self.added_folders().next()) {
            return self.usable(dir);
        }
        // ネットワークの上は調べないので、待っても分からない
        let dir = self.usable(self.dir_shown())?;
        let project = self.projects.get(&dir);
        self.usable(&project.ok_or("Still looking at this folder: try again")?.root)
    }

    /// 選べるフォルダ。初めのものは、選ばなければ使うもの。
    fn agent_folders(&self) -> Vec<PathBuf> {
        let project = self.projects.get(self.dir_shown()).map(|project| project.root.clone());
        let mut all: Vec<_> = self.dir_to_start_in().into_iter().collect();
        for dir in self.added_folders().map(Path::to_owned).chain(project) {
            if !all.iter().any(|known| paths::same_file(known, &dir, &self.env)) {
                all.push(dir);
            }
        }
        all.retain(|dir| !paths::is_network(dir));
        all
    }

    pub(super) fn launch(&self, command: &str) -> Result<Launch, String> {
        let is_new = [NEW, RESUME].contains(&command);
        let dir = if is_new { self.dir_to_start_in() } else { self.agent_dir() };
        // 別の会話のために選び直したエージェントに、この会話を渡さない
        let now = self.features.agent.current().filter(|a| !is_new && a.chosen == self.settings().agent);
        let own = now.and_then(|agent| agent.launch.as_ref()).map(|launch| &launch.name);
        let wanted = own.unwrap_or(&self.settings().agent);
        // エージェントの名前が違うことは、フォルダより先に伝える
        self.launch_in(wanted, PathBuf::new())?;
        self.launch_in(wanted, dir?)
    }

    /// `dir` は、選んだフォルダ。
    pub(super) fn launch_chosen(&self, dir: &str) -> Result<Launch, String> {
        self.launch_in(&self.settings().agent, self.usable(Path::new(dir))?)
    }

    fn launch_in(&self, wanted: &str, dir: PathBuf) -> Result<Launch, String> {
        let mut all = connections(self.settings());
        // 書いたとおりの名前があれば、それ
        let exact = all.iter().position(|(name, _)| *name == wanted);
        let at = exact.or_else(|| all.iter().position(|(name, _)| name.eq_ignore_ascii_case(wanted)));
        // 大文字と小文字だけが違うなら、開いている会話と同じフォルダ。書き方をそろえておけば、起こすものは `==` で比べられる
        let mut known = self.features.agent.iter().filter_map(Conversation::dir);
        let known = known.find(|known| paths::same_file(known, &dir, &self.env)).map(Path::to_owned);
        let dir = known.unwrap_or(dir);
        let (name, connection) = at
            .map(|at| all.swap_remove(at))
            .ok_or_else(|| format!("No agent is called {wanted}: choose one with M-x agent-select"))?;
        Ok(Launch { name: name.into(), connection, dir })
    }

    /// 尋ねたときに決めたもの。尋ねていなければ、今のもの。
    fn launch_for(&self, subject: Option<&Target>, command: &str) -> Result<Launch, String> {
        let asked = subject.and_then(Target::get::<Launch>);
        asked.map_or_else(|| self.launch(command), |launch| Ok(launch.clone()))
    }

    pub(super) fn trusts_launch(&self, launch: &Launch) -> bool {
        self.settings().agent_folders.iter().any(|t| paths::same_file(t, &launch.dir, &self.env))
    }

    fn trust_launch(&mut self, launch: &Launch) -> CommandResult {
        let setting = Setting::find("agentTrustedFolders").ok_or("No such setting")?;
        self.include_in_setting(setting, json!(launch.dir));
        Ok(())
    }
}

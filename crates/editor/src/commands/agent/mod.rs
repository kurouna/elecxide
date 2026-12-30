//! AI のコーディングエージェントと話すサイドバー。上に会話、下に依頼を書く所を並べる。
//!
//! 会話の中身と、相手とのやり取りの言葉は `agent` クレートにある。ここが知るのは、名前と起動する行だけで、
//! どの会社の LLM か、どんな約束で話しているかは知らない。

mod choose;
mod compose;
mod session;
mod show;

use ::agent::PRESETS;
use serde_json::json;
use settings::Setting;

use crate::command::{ArgSpec, Ask, CommandResult, CommandSpec, Context};
use crate::commands::panels::panel::{self, Body, PanelSpec};
use crate::commands::prompt::yes_or_no;
use crate::commands::{INTERNAL, LAYOUT, NONE};
use crate::input::keymap::Layer;
use crate::window::windows::Edge;

pub(super) use session::Agent;

/// 会話のキーと、依頼を書く所のキー。
pub(super) const TALK_LAYER: Layer = Layer("agent-talk");
pub(super) const COMPOSER_LAYER: Layer = Layer("agent-composer");

pub(in crate::commands) const PANEL: PanelSpec =
    PanelSpec { name: "agent", title: "Agent", edge: Edge::Right, body: Body::Kept(|e| e.agent_panes()) };

const TOGGLE: &str = "toggle-agent-sidebar";
const SEND: &str = "agent-send";
const STOP: &str = "agent-stop";
const ALLOW: &str = "agent-allow";
const REJECT: &str = "agent-reject";
const NEW: &str = "agent-new-conversation";
const SET_OPTION: &str = "agent-set-option";

const NOT_RUNNING: &str = "The agent is not running: send a message to start it";
const REFUSED: &str = "Not allowed: the agent was not started";

/// 初めてのフォルダなら、触らせてよいか尋ねる。始めないのなら尋ねない。
const TRUST: ArgSpec = yes_or_no(|ask| {
    let (name, _) = ask.editor.agent_line().unwrap_or_default();
    format!("Let {name} read, change and run things in this folder? (y or n) ")
})
.details(|ask| {
    let (_, line) = ask.editor.agent_line().unwrap_or_default();
    let dir = ask.editor.agent_dir(ask.command.name == NEW);
    vec![format!("Folder:   {}", dir.display()), format!("Command:  {line}")]
})
.needed(|ask| starts(ask) && !ask.editor.trusts_agent(ask.command.name == NEW));

/// このコマンドで、エージェントを起こすことになるか。
fn starts(ask: &Ask<'_>) -> bool {
    let e = ask.editor;
    match ask.command.name {
        TOGGLE => !e.is_in_agent_panel() && e.is_agent_fresh() && !e.is_agent_running(),
        SEND => !e.is_agent_running() && !e.composed().trim().is_empty(),
        _ => true,
    }
}

/// 尋ねた答えを確かめ、信頼したことを覚える。
fn trusted(c: &mut Context<'_>, is_new: bool) -> CommandResult {
    if c.editor.trusts_agent(is_new) {
        return Ok(());
    }
    if c.arg(0) != "y" {
        return Err(REFUSED.into());
    }
    let setting = Setting::find("agentTrustedFolders").ok_or("No such setting")?;
    let dir = c.editor.agent_dir(is_new);
    let known: Vec<_> = c.editor.settings().agent_folders.iter().chain([&dir]).collect();
    let known = json!(known);
    c.editor.change_setting(setting, known);
    Ok(())
}

pub(super) const COMMANDS: &[&[CommandSpec]] = &[
    &[
        CommandSpec::new(TOGGLE, "Show or hide the coding agent", NONE, |c| {
            let needs_start =
                !c.editor.is_in_agent_panel() && c.editor.is_agent_fresh() && !c.editor.is_agent_running();
            if needs_start {
                trusted(c, false)?;
            }
            panel::toggle(c, &PANEL)?;
            if needs_start { c.editor.start_agent() } else { Ok(()) }
        })
        .args(&[TRUST]),
        CommandSpec::new(NEW, "Start a new conversation with the coding agent", LAYOUT, |c| {
            if c.arg(1) == "n" {
                return Ok(());
            }
            trusted(c, true)?;
            c.editor.open_panel(&PANEL);
            c.editor.renew_agent()
        })
        .args(&[
            TRUST,
            yes_or_no(|_| "The agent is still working: stop it and start again? (y or n) ".into())
                .needed(|ask| ask.editor.is_agent_busy() && ask.args.first().is_none_or(|a| a != "n")),
        ]),
        CommandSpec::new(STOP, "Stop what the coding agent is doing", NONE, |c| c.editor.stop_agent()),
        CommandSpec::new(ALLOW, "Allow what the coding agent asks to do", NONE, |c| {
            c.editor.answer_agent(true)
        }),
        CommandSpec::new(REJECT, "Reject what the coding agent asks to do", NONE, |c| {
            c.editor.answer_agent(false)
        }),
        CommandSpec::new("agent-press", "Open or press what is at the cursor", INTERNAL, |c| {
            let at = c.doc().cursor();
            c.editor.follow_link(at, c.host)
        }),
    ],
    choose::COMMANDS,
    compose::COMMANDS,
];

/// 選べるエージェントの名前。使う人が足したものが先。
fn names(settings: &settings::Settings) -> Vec<&str> {
    let own = settings.agents.keys().map(String::as_str);
    let known = PRESETS.iter().map(|p| p.name).filter(|name| !settings.agents.contains_key(*name));
    own.chain(known).collect()
}

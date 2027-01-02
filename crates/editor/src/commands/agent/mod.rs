//! AI のコーディングエージェントと話すサイドバー。上に会話、下に依頼を書く所を並べる。
//!
//! 会話の中身と、相手とのやり取りの言葉は `agent` クレートにある。ここが知るのは、名前とつなぎ方だけで、
//! どの会社の LLM か、どんな約束で話しているかは知らない。つなぎ方の中も見ない。

mod answer;
mod choose;
mod compose;
mod conversation;
mod launch;
mod mention;
mod notice;
mod past;
mod session;
mod show;

use ::agent::AnswerKind;
use launch::{FOLDER, TRUST, ask_about, subject, trusted};

use crate::command::CommandSpec;
use crate::commands::panels::panel::{self, Body, PanelSpec};
use crate::commands::prompt::yes_or_no;
use crate::commands::{INTERNAL, LAYOUT, NONE};
use crate::model::layer::Layer;
use crate::window::windows::Edge;

pub(super) use conversation::Conversation;
pub(super) use past::PastTalks;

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
const RESUME: &str = "agent-resume-conversation";
const OPEN_PAST: &str = "agent-open-past-conversation";
const SHOW_NOTICE: &str = "agent-show-notice";
const SET_OPTION: &str = "agent-set-option";
const MENTION: &str = "agent-mention-file";
const COMMAND: &str = "agent-insert-command";
const TYPE_MENTION: &str = "agent-type-at-sign";
const TYPE_COMMAND: &str = "agent-type-slash";
const PICK_FILE: &str = "agent-pick-file";
const PICK_COMMAND: &str = "agent-pick-command";

const NOT_RUNNING: &str = "The agent is not running: send a message to start it";
pub(super) const COMMANDS: &[&[CommandSpec]] = &[
    &[
        CommandSpec::new(TOGGLE, "Show or hide the coding agent", NONE, |c| {
            if !c.editor.opening_starts_agent() {
                return panel::toggle(c, &PANEL);
            }
            let launch = trusted(c);
            // 起こせない訳があっても、開いて、ほかのエージェントを選べる
            if launch.is_ok() || c.arg(0).is_empty() {
                panel::toggle(c, &PANEL)?;
            }
            c.editor.start_agent(launch?);
            Ok(())
        })
        .subject(|e| subject(e, TOGGLE))
        .args(&[TRUST]),
        CommandSpec::new(
            NEW,
            "Start a new conversation with the agent; C-u asks for the folder",
            LAYOUT,
            |c| {
                if c.prefix.is_some() {
                    let dir = c.arg(2).to_owned();
                    return ask_about(c, &dir);
                }
                if c.arg(1) == "n" {
                    return Ok(());
                }
                // 起こせないなら、前の話を残す
                let launch = trusted(c)?;
                c.editor.open_panel(&PANEL);
                c.editor.renew_agent(launch, None);
                Ok(())
            },
        )
        .subject(|e| subject(e, NEW))
        .args(&[
            TRUST,
            yes_or_no(|_| "The agent is still working: stop it and start again? (y or n) ".into()).needed(
                |ask| {
                    let is_refused = ask.args.first().is_some_and(|a| a == "n");
                    ask.prefix.is_none() && ask.editor.is_agent_busy() && !is_refused
                },
            ),
            FOLDER,
        ]),
        CommandSpec::new(STOP, "Stop what the coding agent is doing", NONE, |c| c.editor.stop_agent()),
        CommandSpec::new(ALLOW, "Allow what the coding agent asks to do", NONE, |c| {
            c.editor.answer_agent(AnswerKind::AllowOnce, c.host)
        }),
        CommandSpec::new(REJECT, "Reject what the coding agent asks to do", NONE, |c| {
            c.editor.answer_agent(AnswerKind::RejectOnce, c.host)
        }),
        CommandSpec::new(SHOW_NOTICE, "Show the conversation that the mode line tells about", NONE, |c| {
            c.editor.show_notice()
        }),
        CommandSpec::new("agent-press", "Open or press what is at the cursor", INTERNAL, |c| {
            let at = c.doc().cursor();
            c.editor.follow_link(at, c.host)
        }),
    ],
    choose::COMMANDS,
    compose::COMMANDS,
    past::COMMANDS,
    mention::COMMANDS,
];

//! AI の CLI に、選んだ文字について尋ねる。
//!
//! 指示も選んだ文字も標準入力で送る。シェルに読ませるのは設定の 1 行だけなので、本文に何が書いてあっても実行されない。

use ::shell::{Errors, is_over, prompt};
use settings::Settings;

use super::once::{self, Asked, Program};
use crate::command::{ArgSpec, Ask, CommandResult, CommandSpec, Context, Source};
use crate::commands::PREFIX_EDITS;
use crate::commands::prompt::yes_or_no;
use crate::editor::Editor;

/// 使える CLI。
struct Agent {
    command: &'static str,
    program: Program,
    line: fn(&Settings) -> &str,
}

const fn agent(
    command: &'static str,
    name: &'static str,
    output: &'static str,
    setting: &'static str,
    line: fn(&Settings) -> &str,
    errors: Errors,
) -> Agent {
    let seconds = |s: &Settings| s.agent_timeout;
    let program = Program { name, output, language: "Markdown", errors, seconds, setting: Some(setting) };
    Agent { command, program, line }
}

static AGENTS: [Agent; 3] = [
    agent(
        "claude-cli",
        "Claude",
        "*Claude Output*",
        "claudeCliCommand",
        |s| &s.claude_command,
        Errors::Always,
    ),
    agent(
        "antigravity-cli",
        "Antigravity",
        "*Antigravity Output*",
        "antigravityCliCommand",
        |s| &s.antigravity_command,
        Errors::Always,
    ),
    // 進み具合をエラー出力に書き続ける
    agent("codex-cli", "Codex", "*Codex Output*", "codexCliCommand", |s| &s.codex_command, Errors::OnFailure),
];

/// `antigravity-cli` の別名。
const ALIAS: &str = "agy-cli";

fn agent_of(command: &str) -> &'static Agent {
    let command = if command == ALIAS { "antigravity-cli" } else { command };
    AGENTS.iter().find(|a| a.command == command).unwrap_or(&AGENTS[0])
}

/// 選んでいる文字。無ければ空。
fn region(editor: &Editor) -> String {
    let text = editor.buffer().text();
    editor.view().region(text).map(|range| text.slice(range).into_owned()).unwrap_or_default()
}

const ARGS: &[ArgSpec] = &[
    ArgSpec::new(Source::Text("ai-cli"), |ask| format!("{}: ", agent_of(ask.command.name).program.name))
        .check(|ask, typed| {
            if typed.trim().is_empty() && region(ask.editor).trim().is_empty() {
                return Err("Type an instruction, or select some text first".into());
            }
            Ok(typed)
        }),
    yes_or_no(|ask| {
        let count = region(ask.editor).chars().count();
        format!("Send {count} characters to {}? (y or n) ", agent_of(ask.command.name).program.name)
    })
    .needed(|ask| is_over(&region(ask.editor), ask.editor.settings().agent_confirm_chars)),
    once::restart(
        |ask| once::ask_restart(&agent_of(ask.command.name).program),
        |ask: &Ask<'_>| {
            ask.args.get(1).is_none_or(|answer| answer != "n")
                && once::is_running(ask.editor, &agent_of(ask.command.name).program)
        },
    ),
];

const fn command(name: &'static str, doc: &'static str) -> CommandSpec {
    CommandSpec::new(name, doc, PREFIX_EDITS, ask).args(ARGS)
}

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    command("claude-cli", "Ask Claude Code about the region"),
    command("antigravity-cli", "Ask Antigravity about the region"),
    command(ALIAS, "Ask Antigravity about the region"),
    command("codex-cli", "Ask Codex about the region"),
];

fn ask(c: &mut Context<'_>) -> CommandResult {
    if c.arg(1) == "n" {
        return Ok(());
    }
    let agent = agent_of(c.command);
    let text = region(c.editor);
    let doc = c.editor.pane();
    let range = doc.region().unwrap_or(doc.cursor()..doc.cursor());
    let input = prompt(c.arg(0), &text, c.editor.buffer().language.name);
    let standard = Settings::default();
    let line = Some((agent.line)(c.editor.settings())).filter(|line| !line.trim().is_empty());
    let line = line.unwrap_or((agent.line)(&standard)).to_owned();
    let label = format!("Asking {}", agent.program.name);
    let asked = Asked { line, input: Some(input), label, restarts: c.arg(2) == "y", range };
    once::run(c, &agent.program, asked)
}

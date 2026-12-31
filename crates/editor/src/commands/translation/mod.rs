//! 選んだ文字かバッファの全体を訳す。どのエンジンで訳すかは知らない。

mod session;

use std::borrow::Cow;
use std::ops::Range;

use ::translate::{Job, LANGUAGES, Language, Style, check, default_target};

use crate::command::{
    Accepts, ArgSpec, Ask, Candidate, CommandResult, CommandSpec, Context, NOTHING, Picker, Source,
};
use crate::commands::prompt::{ask_restart, matching, yes_or_no};
use crate::commands::text::rectangle;
use crate::commands::{EDITS, NONE};
use crate::editor::Editor;

pub(crate) use session::Translator;

const REGION: &str = "translate-region";
const REGION_REPLACE: &str = "translate-region-replace";

pub(super) const COMMANDS: &[&[CommandSpec]] = &[&[
    CommandSpec::new(REGION, "Translate the region and show it beside", NONE, |c| start(c, false))
        .args(ARGS)
        .requires(has_region),
    CommandSpec::new(REGION_REPLACE, "Replace the region with its translation", EDITS, |c| start(c, true))
        .args(ARGS)
        .requires(has_region),
    CommandSpec::new("translate-buffer", "Translate the whole buffer and show it beside", NONE, |c| {
        start(c, false)
    })
    .args(ARGS)
    .requires(|e| can_translate(e, 0..e.buffer().text().len())),
    CommandSpec::new(
        "translate-buffer-replace",
        "Replace the whole buffer with its translation",
        EDITS,
        |c| start(c, true),
    )
    .args(ARGS)
    .requires(|e| can_translate(e, 0..e.buffer().text().len())),
    CommandSpec::new("translate-stop-engine", "Stop the translation engine and free its memory", NONE, |c| {
        let is_running = c.editor.stop_translator();
        c.echo(if is_running { "Translation engine stopped" } else { "Translation engine is not running" });
        Ok(())
    }),
]];

const ARGS: &[ArgSpec] = &[
    yes_or_no(|_| ask_restart("Translation")).needed(|ask| ask.editor.is_translating()),
    ArgSpec::new(
        Source::Pick(&Picker {
            history: "",
            candidates: |_, typed| {
                let label = |l: &Language| format!("{:<8} {}", l.code, l.name);
                let labels: Vec<_> = LANGUAGES.iter().map(|l| (l, label(l))).collect();
                let found = matching(labels.iter().map(|(_, label)| label.as_str()), typed);
                let named = |c: &Candidate| labels.iter().find(|(_, label)| label == c.label());
                let found = found.iter().filter_map(named);
                found.map(|(l, label)| Candidate::labelled(l.code.into(), label.clone())).collect()
            },
            accepts: Accepts::One,
            // そのまま確定すれば、既定の訳先
            select: |ask, typed, all| {
                // 決めるには本文を読むので、打ち始めたら求めない
                if !typed.is_empty() {
                    return None;
                }
                let code = default_target(&source(ask.editor, ask.command.name)).code;
                all.iter().position(|c| c.value == code)
            },
        }),
        |_| "Translate to: ".into(),
    )
    .check(|_, typed| match Language::find(&typed) {
        _ if typed.trim().is_empty() => Ok(String::new()),
        Some(language) => Ok(language.code.into()),
        None => Err(format!("Unknown language: {}", typed.trim())),
    })
    .needed(is_asked)
    .latin(),
    ArgSpec::new(
        Source::Pick(&Picker {
            history: "",
            candidates: |_, typed| {
                let mut all = matching(["polite", "plain"], typed);
                if typed.is_empty() {
                    all.insert(0, Candidate::labelled(String::new(), "leave it to the model".into()));
                }
                all
            },
            accepts: Accepts::One,
            select: NOTHING,
        }),
        |_| "Style: ".into(),
    )
    .check(|_, typed| {
        let typed = typed.trim().to_lowercase();
        if typed.is_empty() || style(&typed).is_some() { Ok(typed) } else { Err("polite or plain".into()) }
    })
    .needed(|ask| is_asked(ask) && target(ask.editor, ask.command.name, ask.args).has_styles())
    .latin(),
];

/// 訳先と文体を尋ねるか。`C-u` を付けたときだけで、始め直さないと答えたら尋ねない。
fn is_asked(ask: &Ask<'_>) -> bool {
    ask.prefix.is_some() && ask.args.first().is_none_or(|answer| answer != "n")
}

fn style(name: &str) -> Option<Style> {
    match name {
        "polite" => Some(Style::Polite),
        "plain" => Some(Style::Plain),
        _ => None,
    }
}

/// 選んだ訳先か、原文で決まる既定。
fn target(editor: &Editor, command: &str, args: &[String]) -> &'static Language {
    let chosen = args.get(1).and_then(|code| Language::find(code));
    chosen.unwrap_or_else(|| default_target(&source(editor, command)))
}

fn region(e: &Editor) -> Option<Range<usize>> {
    e.view().region(e.buffer().text()).filter(|r| !r.is_empty())
}

/// 訳す範囲。
fn range(e: &Editor, command: &str) -> Range<usize> {
    let is_region = [REGION, REGION_REPLACE].contains(&command);
    let region = if is_region { region(e) } else { None };
    region.unwrap_or(0..e.buffer().text().len())
}

fn source<'e>(e: &'e Editor, command: &str) -> Cow<'e, str> {
    e.buffer().text().slice(range(e, command))
}

fn has_region(e: &Editor) -> CommandResult {
    rectangle::refuse(e.view())?;
    let region = region(e).ok_or("No region: use translate-buffer for the whole buffer")?;
    can_translate(e, region)
}

fn can_translate(e: &Editor, range: Range<usize>) -> CommandResult {
    check(e.buffer().text().chunks(range))
}

fn start(c: &mut Context<'_>, replaces: bool) -> CommandResult {
    if c.arg(0) == "n" {
        return Ok(());
    }
    let range = range(c.editor, c.command);
    let text = source(c.editor, c.command).into_owned();
    let job = Job { text, target: target(c.editor, c.command, c.args), style: style(c.arg(2)) };
    let is_whole = c.command.starts_with("translate-buffer");
    let place = if replaces { c.editor.place(range, is_whole) } else { None };
    c.editor.translate(job, place);
    Ok(())
}

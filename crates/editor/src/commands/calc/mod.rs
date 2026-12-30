//! 電卓。計算そのものは `calc` クレートで、ここは本文から読み、答えを本文やキルリングへ渡す。

mod report;
mod rewrite;
mod summary;
mod theory;

use std::fmt::Display;
use std::ops::Range;

use ::calc::{RandomRange, counted, describe, evaluate, extract_at, grouped, number, numbers};
use constants::calc::{MAX_RANDOM_COUNT, RANDOM_RANGE};

use crate::command::{ArgSpec, Ask, CommandResult, CommandSpec, Context, Prefix, Source, Traits};
use crate::commands::text::rectangle;
use crate::commands::{EDITS, LAYOUT, NO_REGION, PREFIX_EDITS, REGION};
use crate::editor::Editor;
use crate::input::keymap::Layer;
use crate::model::listing::Page;
use crate::model::undo::EditKind;
use crate::outside::files::Pane;

/// 一覧のバッファのキー。
pub(super) const LAYER: Layer = Layer("calc");

/// 選択から答えを出すコマンド。
const ANSWERS: Traits = REGION.union(PREFIX_EDITS);
/// 答えが何行にもなるコマンド。
const LISTS: Traits = ANSWERS.union(LAYOUT);

const NO_NUMBERS: &str = "Calc: no numbers in the region";

#[derive(Debug, Default)]
pub(crate) struct Calc {
    /// 直前の答え。式の中では `ans`。
    answer: Option<f64>,
    /// 前に使った乱数の範囲。
    range: Option<String>,
}

pub(super) const COMMANDS: &[&[CommandSpec]] = &[
    &[
        CommandSpec::new("calc", "Evaluate an expression and show the result", PREFIX_EDITS, |c| {
            let input = c.arg(0).trim().to_owned();
            let value = evaluate(&input, c.editor.features.calc.answer)?;
            let answer = Answer::new(format!("{input} = {}", describe(value)), value);
            let at = target(c);
            give(c, answer, at);
            Ok(())
        })
        .args(&[expression("calc", |_| "Calc: ".into())]),
        CommandSpec::new(
            "calc-eval-region",
            "Replace the selected expression, or the one at point, with its value",
            EDITS,
            eval_region,
        )
        .requires(not_rectangle),
        CommandSpec::new(
            "calc-random",
            "Insert random numbers from a range you type, one per line",
            EDITS,
            random,
        )
        .args(&[ArgSpec::new(Source::Text("random-range"), |_| "Random range: ".into())
            .initial(|ask| ask.editor.features.calc.range.clone().unwrap_or_else(|| RANDOM_RANGE.into()))
            .check(|_, typed| RandomRange::parse(&typed).map(|_| typed))
            // 数が多すぎるなら、範囲を答えさせずに断る
            .needed(|ask| random_count(ask.prefix).is_ok())]),
    ],
    summary::COMMANDS,
    rewrite::COMMANDS,
    report::COMMANDS,
    theory::COMMANDS,
];

/// 式を尋ねる。計算できるまで確定できない。
const fn expression(history: &'static str, label: fn(&Ask<'_>) -> String) -> ArgSpec {
    ArgSpec::new(Source::Text(history), label)
        .check(|ask, typed| evaluate(&typed, ask.editor.features.calc.answer).map(|_| typed))
}

fn failed(reason: impl Display) -> String {
    format!("Calc: {reason}")
}

struct Answer {
    message: String,
    /// キルリングと、前置引数が付いていれば本文にも入れる文字。
    written: String,
    /// 次の式の `ans`。
    value: Option<f64>,
}

impl Answer {
    fn new(message: impl Display, value: f64) -> Self {
        Self { message: message.to_string(), written: number(value), value: Some(value) }
    }
}

fn give(c: &mut Context<'_>, answer: Answer, at: Range<usize>) {
    if c.prefix.is_some() {
        put(c, at, &answer.written);
    }
    c.editor.kill_ring.push(answer.written);
    c.export_kill();
    c.editor.features.calc.remember(answer.value);
    c.echo(answer.message);
}

/// 選択から出した答え。選んだ文字は残し、カーソルの所に入れる。
fn give_here(c: &mut Context<'_>, answer: Answer) -> CommandResult {
    let at = c.doc().cursor();
    give(c, answer, at..at);
    Ok(())
}

/// 行の並ぶ答えを、隣のペインに見せる。前置引数が付いていれば、カーソルの所に入れる。
fn give_list(c: &mut Context<'_>, name: &str, report: &str) {
    if c.prefix.is_some() {
        let at = c.doc().cursor();
        return put(c, at..at, report);
    }
    let mut page = Page::default();
    report.lines().for_each(|line| page.line(line, [], None));
    let id = c.editor.fill_listing(name, LAYER, page);
    c.editor.visit(id, Pane::Beside { stay: true }, None);
}

impl Calc {
    fn remember(&mut self, answer: Option<f64>) {
        self.answer = answer.filter(|v| v.is_finite()).or(self.answer);
    }
}

fn put(c: &mut Context<'_>, at: Range<usize>, with: &str) {
    let end = at.start + with.len();
    c.doc().replace_to(at, with, EditKind::Paste, end);
}

/// 選んだ文字か、カーソルの所。矩形は 1 つの範囲ではないので、置き換えない。
fn target(c: &mut Context<'_>) -> Range<usize> {
    let doc = c.doc();
    doc.selection().unwrap_or(doc.cursor()..doc.cursor())
}

/// 選んだ文字。矩形なら、表の 1 列として行ごとに切り出す。
fn selected(c: &mut Context<'_>) -> Result<String, String> {
    if c.doc().view.is_rectangle() {
        let rectangle = rectangle::current(c)?;
        return Ok(rectangle.rows(c.doc().text())?.join("\n"));
    }
    let doc = c.doc();
    Ok(doc.text().slice(doc.region().ok_or(NO_REGION)?).into_owned())
}

/// 選んだ文字の中の数。1 つも無ければ断る。
fn values(c: &mut Context<'_>) -> Result<Vec<f64>, String> {
    let values: Vec<_> = numbers(&selected(c)?).into_iter().map(|n| n.value).collect();
    if values.is_empty() { Err(NO_NUMBERS.into()) } else { Ok(values) }
}

fn not_rectangle(editor: &Editor) -> CommandResult {
    if editor.view().is_rectangle() {
        return Err("Calc: this command does not work on a rectangular selection".into());
    }
    Ok(())
}

fn eval_region(c: &mut Context<'_>) -> CommandResult {
    let answer = c.editor.features.calc.answer;
    let doc = c.doc();
    let (range, value) = if let Some(range) = doc.selection() {
        let text = doc.text().slice(range.clone());
        // 行ごと選んでも、行末の改行は残す
        let start = range.start + text.len() - text.trim_start().len();
        (start..start + text.trim().len(), evaluate(&text, answer).map_err(failed)?)
    } else {
        let line = doc.cursor_line();
        let found = extract_at(&doc.text().slice(line.clone()), doc.cursor() - line.start, answer);
        let found = found.ok_or("Calc: no expression at point")?;
        (line.start + found.range.start..line.start + found.range.end, found.value)
    };
    let source = doc.text().slice(range.clone()).into_owned();
    let written = number(value);
    let with = if c.prefix.is_some() { format!("{source} = {written}") } else { written };
    put(c, range, &with);
    c.editor.features.calc.remember(Some(value));
    c.echo(format!("{source} = {}", describe(value)));
    Ok(())
}

/// 作る乱数の数。`C-u` だけなら 1 つ。
fn random_count(prefix: Option<Prefix>) -> Result<usize, String> {
    let count = if let Some(Prefix::Number(n)) = prefix { n } else { 1 };
    let count = usize::try_from(count).ok().filter(|_| (1..=MAX_RANDOM_COUNT).contains(&count));
    count.ok_or_else(|| {
        failed(format_args!("choose between 1 and {} numbers", grouped(MAX_RANDOM_COUNT as f64)))
    })
}

fn random(c: &mut Context<'_>) -> CommandResult {
    let count = random_count(c.prefix)?;
    let range = RandomRange::parse(c.arg(0))?;
    let drawn = range.draw(count, c.host.seed());
    let at = target(c);
    put(c, at, &drawn.join("\n"));
    if let [one] = drawn.as_slice() {
        c.editor.features.calc.remember(one.parse().ok());
        c.echo(format!("Random: {one} ({range})"));
    } else {
        c.echo(format!("Inserted {} ({range})", counted(count, "random number")));
    }
    c.editor.features.calc.range = Some(range.to_string());
    Ok(())
}

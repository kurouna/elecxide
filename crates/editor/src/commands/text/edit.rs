use constants::editing::DATETIME_FORMATS;
use text::{Text, display_width};
use transform::{Edits, format_datetime};

use crate::command::{
    Accepts, ArgSpec, CommandResult, CommandSpec, Context, NOTHING, Picker, Source, repeated,
};
use crate::commands::prompt;
use crate::commands::text::rectangle;
use crate::commands::text::typing;
use crate::commands::{EDITS, EDITS_FIELD, FIELD, NONE};
use crate::model::doc::{Doc, Point};
use crate::model::undo::EditKind;

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("newline", "Insert a newline", EDITS, |c| typing::newline(c, false)),
    CommandSpec::new("newline-and-indent", "Insert a newline and indent", EDITS, |c| {
        typing::newline(c, true)
    }),
    CommandSpec::new("open-line", "Insert a newline after point", EDITS, open_line),
    CommandSpec::new("insert-tab-spaces", "Insert spaces for one tab stop", EDITS, tab),
    CommandSpec::new("delete-char", "Delete the character after point", EDITS_FIELD, |c| delete(c, 1)),
    CommandSpec::new("backward-delete-char", "Delete the character before point", EDITS_FIELD, |c| {
        delete(c, -1)
    }),
    CommandSpec::new(
        "delete-horizontal-space",
        "Delete all spaces and tabs around point",
        EDITS_FIELD,
        |c| {
            let before_only = c.prefix.is_some();
            spaces(c, 0, before_only, false)
        },
    ),
    CommandSpec::new("just-one-space", "Delete all but one space around point", EDITS_FIELD, |c| {
        let keep = c.count().max(0) as usize;
        spaces(c, keep, false, false)
    }),
    CommandSpec::new(
        "just-one-space-extended",
        "Same as just-one-space, including full-width",
        EDITS_FIELD,
        |c| {
            let keep = c.count().max(0) as usize;
            spaces(c, keep, false, true)
        },
    ),
    CommandSpec::new("transpose-chars", "Swap the two characters around point", EDITS_FIELD, |c| {
        swap(c, transpose_chars)
    }),
    CommandSpec::new("transpose-words", "Swap the two words around point", EDITS_FIELD, |c| {
        swap(c, transpose_words)
    }),
    CommandSpec::new("transpose-lines", "Swap the current line with the one above it", EDITS, |c| {
        swap(c, transpose_lines)
    }),
    CommandSpec::new("transpose-sentences", "Swap the two sentences around point", EDITS, |c| {
        swap(c, |doc| exchange(doc, transform::transpose_sentences))
    }),
    CommandSpec::new("transpose-paragraphs", "Swap the two paragraphs around point", EDITS, |c| {
        swap(c, |doc| exchange(doc, transform::transpose_paragraphs))
    }),
    CommandSpec::new("insert-datetime", "Insert the current date and time", EDITS, |c| {
        let format = if c.arg(0).is_empty() { &c.editor.settings().datetime_format } else { c.arg(0) };
        let now = format_datetime(&c.host.now(), format);
        let mut doc = c.doc();
        let at = doc.cursor();
        doc.replace(at..at, &now, EditKind::Paste);
        Ok(())
    })
    .args(&[ArgSpec::new(DATETIME_FORMAT, |ask| {
        format!("DateTime format (default {}): ", ask.editor.settings().datetime_format)
    })
    .needed(|ask| ask.prefix.is_some())]),
    CommandSpec::new("upcase-word", "Uppercase to the end of the word", EDITS_FIELD, |c| {
        change_case(c, |s| s.to_uppercase())
    }),
    CommandSpec::new("downcase-word", "Lowercase to the end of the word", EDITS_FIELD, |c| {
        change_case(c, |s| s.to_lowercase())
    }),
    CommandSpec::new("capitalize-word", "Capitalize the word", EDITS_FIELD, |c| change_case(c, capitalize)),
    CommandSpec::new("undo", "Undo the last change", FIELD, |c| history(c, false)),
    CommandSpec::new("redo", "Redo the last undone change", FIELD, |c| history(c, true)),
    CommandSpec::new("quoted-insert", "Insert the next key as it is", EDITS, |c| {
        c.editor.keyboard.quoting = Some(c.count());
        c.echo("C-q-");
        Ok(())
    }),
    CommandSpec::new("toggle-overwrite-mode", "Toggle overwrite mode", NONE, |c| {
        c.editor.keyboard.overwrite = !c.editor.keyboard.overwrite;
        c.echo(if c.editor.keyboard.overwrite {
            "Overwrite mode enabled"
        } else {
            "Overwrite mode disabled"
        });
        Ok(())
    }),
];

/// 日時の書式。設定の書式と、よく使う書式から選ぶか、書く。
const DATETIME_FORMAT: Source = Source::Pick(&Picker {
    history: "datetime",
    candidates: |ask, typed| {
        let own = ask.editor.settings().datetime_format.as_str();
        let common = DATETIME_FORMATS.iter().copied().filter(|f| *f != own);
        prompt::matching([own].into_iter().chain(common), typed)
    },
    accepts: Accepts::Anything,
    select: NOTHING,
});

/// `transform` の入れ替えを当てる。
fn exchange(doc: &mut Doc<'_>, how: fn(&Text, usize) -> Option<(Edits, usize)>) {
    if let Some((edits, end)) = how(doc.text(), doc.cursor()) {
        doc.edit(&edits, EditKind::Paste, Point::At(end));
    }
}

fn history(c: &mut Context<'_>, redo: bool) -> CommandResult {
    if c.count() == 0 {
        return Ok(());
    }
    let count = c.count().max(1);
    for done in 0..count {
        let mut doc = c.doc();
        if doc.buffer.read_only {
            return Err(crate::model::refusal::READ_ONLY.into());
        }
        if !(if redo { doc.redo() } else { doc.undo() }) {
            if done == 0 {
                return Err(
                    if redo { "No further redo information" } else { "No further undo information" }.into()
                );
            }
            break;
        }
    }
    c.echo(if redo { "Redo!" } else { "Undo!" });
    Ok(())
}

fn tab(c: &mut Context<'_>) -> CommandResult {
    let spaces = repeated(&" ".repeat(c.editor.settings().tab_width), c.count())?;
    let mut doc = c.doc();
    let range = doc.selection().unwrap_or(doc.cursor()..doc.cursor());
    let end = range.start + spaces.len();
    doc.replace_to(range, &spaces, EditKind::Paste, end);
    Ok(())
}

fn open_line(c: &mut Context<'_>) -> CommandResult {
    let newlines = repeated("\n", c.count())?;
    let mut doc = c.doc();
    let at = doc.cursor();
    doc.replace_to(at..at, &newlines, EditKind::Paste, at);
    Ok(())
}

/// 選んでいれば選択範囲を、でなければ `n` 文字を消す。
fn delete(c: &mut Context<'_>, direction: i64) -> CommandResult {
    if c.count() == 0 {
        return Ok(());
    }
    if c.doc().view.is_rectangle() {
        return rectangle::delete(c);
    }
    let n = c.count() * direction;
    let is_plain = direction < 0 && c.prefix.is_none();
    let (is_paired, is_over) = (c.editor.settings().electric_pair, c.editor.keyboard.overwrite);
    let tab_width = c.editor.settings().tab_width;
    let mut doc = c.doc();
    // 自動で入った閉じ括弧も、一緒に消す
    let pair = if is_paired && !is_over && is_plain { typing::empty_pair(&doc) } else { None };
    if let Some(range) = doc.selection().or(pair) {
        doc.replace(range, "", EditKind::Paste);
        return Ok(());
    }
    let from = doc.cursor();
    let mut to = from;
    for _ in 0..n.unsigned_abs() {
        let next = if n > 0 { doc.text().next_grapheme(to) } else { doc.text().prev_grapheme(to) };
        let Some(next) = next else { break };
        to = next;
    }
    if from == to {
        return Err(if n > 0 { "End of buffer" } else { "Beginning of buffer" }.into());
    }
    // 上書き中は、後ろの字の桁を動かさない
    if is_over && n < 0 && from != doc.cursor_line().end {
        let removed = doc.text().slice(to..from).into_owned();
        let column = |at: usize| {
            let line = doc.text().line_start(doc.text().line_of(at));
            display_width(&doc.text().slice(line..at), tab_width)
        };
        // 行をつないだときは、もう右にずれていれば、空けない。幅の無い字だけを消したときは、1 つ空ける
        let least = usize::from(!removed.contains('\n'));
        let blanks = column(from).saturating_sub(column(to)).max(least);
        doc.replace_to(to..from, &" ".repeat(blanks), EditKind::Paste, to);
        return Ok(());
    }
    doc.delete(from.min(to)..from.max(to));
    Ok(())
}

fn spaces(c: &mut Context<'_>, keep: usize, before_only: bool, full_width: bool) -> CommandResult {
    let is_space = |ch: char| ch == ' ' || ch == '\t' || full_width && ch == '\u{3000}';
    let mut doc = c.doc();
    let line = doc.cursor_line();
    let at = doc.cursor();
    let before = doc.text().slice(line.start..at).into_owned();
    let after = doc.text().slice(at..line.end).into_owned();
    let start = line.start + before.trim_end_matches(is_space).len();
    let end = if before_only { at } else { at + (after.len() - after.trim_start_matches(is_space).len()) };
    let kept = " ".repeat(keep);
    doc.replace_to(start..end, &kept, EditKind::Paste, start + keep);
    Ok(())
}

fn swap(c: &mut Context<'_>, step: impl Fn(&mut Doc<'_>)) -> CommandResult {
    let n = c.count();
    if n < 1 {
        return Err("Cannot swap with a zero or negative argument".into());
    }
    c.repeat(n, step);
    Ok(())
}

fn transpose_chars(doc: &mut Doc<'_>) {
    let text = doc.text();
    let at = doc.cursor();
    // 行末では、直前の 2 文字を入れ替える
    let second =
        if matches!(text.char_at(at), None | Some('\n')) { text.prev_grapheme(at) } else { Some(at) };
    let Some(middle) = second else { return };
    let (Some(start), Some(end)) = (text.prev_grapheme(middle), text.next_grapheme(middle)) else { return };
    let swapped = format!("{}{}", text.slice(middle..end), text.slice(start..middle));
    doc.replace_to(start..end, &swapped, EditKind::Paste, end);
}

fn transpose_words(doc: &mut Doc<'_>) {
    let text = doc.text();
    // 2 番目の語は、カーソルから後ろの語。無ければ直前の語
    let end = text.next_word_end(doc.cursor());
    let mut start2 = text.prev_word_start(end);
    let mut end2 = end.min(text.next_word_end(start2));
    if start2 >= end2 {
        return;
    }
    let mut start1 = text.prev_word_start(start2);
    let mut end1 = text.next_word_end(start1);
    if start1 >= start2 || end1 > start2 {
        // 前に語が無ければ、次の語と入れ替える
        let next = text.next_word_end(end2);
        (start1, end1) = (start2, end2);
        (start2, end2) = (text.prev_word_start(next), next);
    }
    if start1 >= end1 || end1 > start2 || start2 >= end2 {
        return;
    }
    let swapped =
        format!("{}{}{}", text.slice(start2..end2), text.slice(end1..start2), text.slice(start1..end1));
    doc.replace_to(start1..end2, &swapped, EditKind::Paste, end2);
}

fn transpose_lines(doc: &mut Doc<'_>) {
    let text = doc.text();
    let line = text.line_of(doc.cursor());
    if line == 0 {
        return;
    }
    let (previous, current) = (text.line_range(line - 1), text.line_range(line));
    let swapped = format!("{}\n{}", text.slice(current.clone()), text.slice(previous.clone()));
    let cursor = if current.end < text.len() { current.end + 1 } else { current.end };
    doc.replace_to(previous.start..current.end, &swapped, EditKind::Paste, cursor);
}

// --- 大文字と小文字 ---

fn capitalize(s: &str) -> String {
    let start = s.find(char::is_alphanumeric).unwrap_or(s.len());
    let mut rest = s[start..].chars();
    let first: String = rest.next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    format!("{}{first}{}", &s[..start], rest.as_str().to_lowercase())
}

/// `n` 語を変えて進む。負なら前の語を変え、カーソルは動かさない。
fn change_case(c: &mut Context<'_>, change: impl Fn(&str) -> String) -> CommandResult {
    let n = c.count();
    if n < 0 {
        let mut doc = c.doc();
        let from = doc.cursor();
        let mut to = from;
        for _ in 0..n.unsigned_abs() {
            to = match doc.text().prev_word_start(to) {
                start if start < to => start,
                _ => break,
            };
        }
        // 語ごとに変える。まとめて変えると、先頭だけを大文字にするものが 1 語にしか効かない
        let (mut at, mut changed) = (to, String::new());
        while at < from {
            let end = doc.text().next_word_end(at).clamp(at + 1, from);
            changed.push_str(&change(&doc.text().slice(at..end)));
            at = end;
        }
        let end = to + changed.len();
        doc.replace_to(to..from, &changed, EditKind::Paste, end);
        return Ok(());
    }
    c.repeat(n, |doc| {
        let range = doc.cursor()..doc.text().next_word_end(doc.cursor());
        let changed = change(&doc.text().slice(range.clone()));
        let end = range.start + changed.len();
        doc.replace_to(range, &changed, EditKind::Paste, end);
    });
    Ok(())
}

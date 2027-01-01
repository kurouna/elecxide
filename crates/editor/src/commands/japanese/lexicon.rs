//! Mozc のユーザー辞書。一覧を見て、登録し、書き換え、消し、取り込む。ファイルを読み書きするのはホスト。

use lexicon::{Answer, Done, Entry, NOUN, Order, PARTS, Word, normalize_reading, part_named};
use style::Face;
use text::{byte_at_column, display_width};

use crate::command::{
    Accepts, ArgSpec, Ask, Candidate, CommandResult, CommandSpec, Context, Picker, Source, counted,
};
use crate::commands::{INTERNAL, TEXT, prompt};
use crate::editor::Editor;
use crate::event::{Effect, Reply, Task};
use crate::input::prompt::completion;
use crate::model::buffer::BufferId;
use crate::model::layer::Layer;
use crate::model::listing::{Page, Target, Thing};
use crate::outside::jobs::Answer as Heard;

pub(in crate::commands) const LAYER: Layer = Layer("mozc-user-dictionary");

const NAME: &str = "*Mozc User Dictionary*";
const LEGEND: &str = "a add  e edit  d delete  i import  g refresh  n/p next/previous  q quit";
const NO_WORD: &str = "No word on this line";

impl Thing for Entry {}

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("mozc-user-dict-list", "List the words in the Mozc user dictionary", TEXT, |c| {
        order(c.editor, Order::List);
        Ok(())
    }),
    CommandSpec::new("mozc-user-dict-add", "Add a word to the Mozc user dictionary", TEXT, |c| {
        let word = word_of(c)?;
        order(c.editor, Order::Add(word));
        Ok(())
    })
    .args(&WORD),
    CommandSpec::new(
        "mozc-user-dict-import",
        "Add the words in a text file to the Mozc user dictionary",
        TEXT,
        |c| {
            let path = c.arg(0).into();
            order(c.editor, Order::Import(path));
            Ok(())
        },
    )
    .args(&[prompt::nearby_file(|_| "Import words from: ".into())]),
    CommandSpec::new("mozc-user-dict-edit", "Change the word on this line", INTERNAL, |c| {
        let old = entry(c.subject.as_ref()).ok_or(NO_WORD)?.clone();
        let new = word_of(c)?;
        order(c.editor, Order::Replace(old, new));
        Ok(())
    })
    .requires(on_a_word)
    .args(&WORD),
    CommandSpec::new("mozc-user-dict-delete", "Delete the word on this line", INTERNAL, |c| {
        if c.arg(0) == "y" {
            let gone = entry(c.subject.as_ref()).ok_or(NO_WORD)?.clone();
            order(c.editor, Order::Delete(gone));
        }
        Ok(())
    })
    .requires(on_a_word)
    .args(&[prompt::yes_or_no(|ask| {
        let word = entry(ask.subject).map(|e| shown(&e.word)).unwrap_or_default();
        format!("Delete {word}? (y or n) ")
    })]),
];

/// 語、よみ、品詞、コメントの順に尋ねる。書き換えるなら、今の値から始める。
const WORD: [ArgSpec; 4] = [
    ArgSpec::new(Source::Text(""), |_| "Word: ".into())
        .initial(|ask| entry(ask.subject).map_or_else(|| selected(ask.editor), |e| e.word.word.clone()))
        .check(|_, typed| if typed.trim().is_empty() { Err("Type a word".into()) } else { Ok(typed) }),
    ArgSpec::new(Source::Text(""), |ask| format!("Reading of {} (hiragana): ", ask.args[0].trim()))
        .initial(|ask| entry(ask.subject).map(|e| e.word.reading.clone()).unwrap_or_default())
        .check(|_, typed| normalize_reading(&typed)),
    ArgSpec::new(Source::Pick(&PART), |ask| format!("Part of speech (default {}): ", PARTS[part(ask)])),
    ArgSpec::new(Source::Text(""), |_| "Comment (optional): ".into())
        .initial(|ask| entry(ask.subject).map(|e| e.word.comment.clone()).unwrap_or_default()),
];

const PART: Picker = Picker {
    history: "",
    candidates: |_, typed| {
        completion::narrow(PARTS.iter().copied(), typed, false).map(Candidate::from).collect()
    },
    accepts: Accepts::Selected,
    // 「名」は「名詞」の一部でもある。打ったとおりの名前があれば、それにする
    select: |ask, typed, found| {
        let exact = found.iter().position(|part| part.value == typed.trim());
        Some(if typed.is_empty() { part(ask) } else { exact.unwrap_or(0) })
    },
};

fn part(ask: &Ask<'_>) -> usize {
    entry(ask.subject).map(|e| e.word.part).filter(|part| *part < PARTS.len()).unwrap_or(NOUN)
}

fn entry(subject: Option<&Target>) -> Option<&Entry> {
    subject?.get()
}

fn on_a_word(e: &Editor) -> CommandResult {
    entry(e.subject().as_ref()).map(|_| ()).ok_or(NO_WORD.into())
}

/// 選んでいる文字。行をまたいでいれば使わない。
fn selected(editor: &Editor) -> String {
    let (view, text) = (editor.view(), editor.buffer().text());
    let region = view.region(text).map(|range| text.slice(range).trim().to_owned());
    region.filter(|s| !s.contains('\n')).unwrap_or_default()
}

fn word_of(c: &Context<'_>) -> Result<Word, String> {
    let part = part_named(c.arg(2)).ok_or("Unknown part of speech")?;
    let [word, reading, comment] = [0, 1, 3].map(|n| c.arg(n).to_owned());
    Word { reading, word, part, comment }.checked()
}

fn shown(word: &Word) -> String {
    format!("{} ({}, {})", word.word, word.reading, part_name(word.part))
}

fn part_name(part: usize) -> String {
    PARTS.get(part).map_or_else(|| part.to_string(), |name| (*name).to_owned())
}

fn order(editor: &mut Editor, order: Order) {
    let profile = editor.settings().mozc_profile_in(&editor.env.config_dir);
    editor.start(Task::Lexicon { profile, order }, None, answered);
}

fn answered(editor: &mut Editor, heard: Heard, _: &mut dyn crate::outside::host::Host) {
    let Reply::Lexicon(answer) = heard.reply else { return };
    let Answer { done, entries } = match answer {
        Ok(answer) => *answer,
        Err(reason) => return editor.fail(reason),
    };
    if done.is_change() {
        editor.effects.push(Effect::ReloadInputMethod);
        editor.forget_candidates();
    }
    let open = editor.buffers.find(|b| b.layer == Some(LAYER));
    let page = page(entries);
    match (open, &done) {
        // 一覧の上で読み直したなら、その場で
        (Some(list), _) if done != Done::Listed || editor.view().buffer == list => {
            refresh(editor, list, page, &done);
        }
        (_, Done::Listed) => _ = editor.show_listing(NAME, LAYER, page),
        _ => {}
    }
    if done != Done::Listed {
        editor.echo(told(&done));
    }
}

/// 開いている一覧を書き直す。足したか書き換えた語があれば、その行へ動く。
fn refresh(editor: &mut Editor, list: BufferId, page: Page, done: &Done) {
    let line_in = |editor: &Editor| {
        let window = editor.window_on(list)?;
        Some(editor.buffers[list].text().line_of(editor.windows.view(window)?.cursor))
    };
    let was = line_in(editor);
    editor.fill_listing(NAME, LAYER, page);
    // 同じ語が、ほかの辞書にもあることがある
    let (new, dictionary) = match done {
        Done::Added { word, .. } => (Some(word), None),
        Done::Replaced { old, new, .. } => (Some(new), Some(&old.dictionary)),
        _ => (None, None),
    };
    let buffer = &editor.buffers[list];
    let listing = buffer.listing.as_ref();
    let lines = (0..listing.map_or(0, |l| l.len())).filter_map(|i| listing?.get(i));
    let mut lines = lines.filter(|(_, target)| {
        let entry = target.get::<Entry>();
        entry.map(|e| &e.word) == new
            && dictionary.is_none_or(|name| entry.is_some_and(|e| e.dictionary == *name))
    });
    let last = buffer.text().line_count() - 1;
    let line = new.and_then(|_| lines.next()).map(|(line, _)| line).or(was).unwrap_or(0).min(last);
    editor.point_to(list, line);
}

fn told(done: &Done) -> String {
    match done {
        Done::Listed => String::new(),
        Done::Added { word, is_new: true } => format!("Added {}", shown(word)),
        Done::Added { word, is_new: false } => format!("{} is already there", shown(word)),
        Done::Replaced { old, new, is_new: true } => format!("Changed {} to {}", old.word.word, shown(new)),
        Done::Replaced { old, .. } => format!("{} was not changed", old.word.word),
        Done::Deleted { entry, was_there: true } => format!("Deleted {}", entry.word.word),
        Done::Deleted { entry, .. } => format!("{} was already gone", entry.word.word),
        Done::Imported { added, existing, invalid, unknown, skipped, skipped_parts } => {
            let mut told = format!("Imported {} ({existing} already there", counted(*added, "word"));
            if *invalid > 0 {
                told += &format!(", {} not read", counted(*invalid, "line"));
            }
            told.push(')');
            if !unknown.is_empty() {
                told += &format!("; as {} for unknown parts of speech: {}", PARTS[NOUN], unknown.join(" "));
            }
            if *skipped > 0 {
                let parts = skipped_parts.join(" ");
                told += &format!(
                    "; left out {} Mozc has no part of speech for: {parts}",
                    counted(*skipped, "word")
                );
            }
            told
        }
    }
}

fn page(mut entries: Vec<Entry>) -> Page {
    let key = |e: &Entry| (e.word.reading.clone(), e.word.word.clone(), e.dictionary.clone());
    entries.sort_by_cached_key(key);
    let mut page = Page::default();
    let heading = row(["Reading", "Word", "Part of speech", "Dictionary", "Comment"]);
    page.line(LEGEND, [(0..LEGEND.len(), Face::Comment)], None);
    page.line("", [], None);
    page.line(&heading, [(0..heading.len(), Face::Heading)], None);
    if entries.is_empty() {
        page.line("(no words yet)", [], None);
    }
    for entry in entries {
        let part = part_name(entry.word.part);
        let Word { reading, word, comment, .. } = &entry.word;
        let line = row([reading, word, &part, &entry.dictionary, comment]);
        page.line(&line, [], Some(Target::own(entry)));
    }
    page
}

/// 全角の文字があっても、列をそろえる。長いものは切る。
fn row(cells: [&str; 5]) -> String {
    let [cells @ .., comment] = cells;
    let mut line = String::new();
    for (cell, columns) in cells.into_iter().zip(constants::lexicon::COLUMNS) {
        let mut fitted = cell.replace(char::is_control, " ");
        if display_width(&fitted, 1) > columns {
            fitted.truncate(byte_at_column(&fitted, columns - 2, 1));
            fitted.push('…');
        }
        let blank = columns.saturating_sub(display_width(&fitted, 1)) + 2;
        line += &format!("{fitted}{}", " ".repeat(blank));
    }
    (line + &comment.replace(char::is_control, " ")).trim_end().to_owned()
}

use text::{Direction, normalize_newlines};

use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::{INTERNAL, NONE};
use crate::editor::Editor;
use crate::input::mode::Mode;
use crate::model::buffer::Buffer;
use crate::search::isearch::Search;

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("isearch-forward", "Search forward as you type", NONE, |c| {
        start(c, Direction::Forward, false)
    }),
    CommandSpec::new("isearch-backward", "Search backward as you type", NONE, |c| {
        start(c, Direction::Backward, false)
    }),
    CommandSpec::new("isearch-forward-regexp", "Search forward for a regexp", NONE, |c| {
        start(c, Direction::Forward, true)
    }),
    CommandSpec::new("isearch-backward-regexp", "Search backward for a regexp", NONE, |c| {
        start(c, Direction::Backward, true)
    }),
    CommandSpec::new("isearch-repeat-forward", "Go to the next match", INTERNAL, |c| {
        repeat(c, Direction::Forward)
    }),
    CommandSpec::new("isearch-repeat-backward", "Go to the previous match", INTERNAL, |c| {
        repeat(c, Direction::Backward)
    }),
    CommandSpec::new(
        "isearch-delete-char",
        "Delete the last character of the search string",
        INTERNAL,
        |c| {
            let query = c.editor.mode.search().map(|s| s.query.clone()).unwrap_or_default();
            let mut chars = query.chars();
            chars.next_back();
            c.editor.set_query(chars.as_str().to_owned());
            Ok(())
        },
    ),
    CommandSpec::new("isearch-yank-word", "Add the next word to the search string", INTERNAL, |c| {
        // 後ろ向きでは、カーソルは一致の始まりにある
        let found = c.editor.mode.search().and_then(|s| s.at());
        let doc = c.doc();
        let start = found.map_or(doc.cursor(), |found| found.end);
        let word = doc.text().slice(start..doc.text().next_word_end(start)).into_owned();
        c.editor.extend_search(&word);
        Ok(())
    }),
    CommandSpec::new("isearch-yank-kill", "Add the last kill to the search string", INTERNAL, |c| {
        c.import_kill();
        let kill = c.editor.kill_ring.current().ok_or("Kill ring is empty")?.text.clone();
        c.editor.extend_search(&kill);
        Ok(())
    }),
    CommandSpec::new("isearch-exit", "End the search here", INTERNAL, |c| {
        c.editor.finish_search();
        Ok(())
    }),
    CommandSpec::new("isearch-abort", "End the search and go back", INTERNAL, |c| {
        if let Some(search) = c.editor.mode.take_search() {
            c.doc().set_cursor(search.origin.at());
        }
        Err("Quit".into())
    }),
];

fn start(c: &mut Context<'_>, direction: Direction, regexp: bool) -> CommandResult {
    let doc = c.doc();
    let origin = doc.buffer.marker(doc.view.cursor);
    let case_sensitive = c.editor.settings().case_sensitive_search;
    let search = Search::new(origin, direction, regexp, case_sensitive);
    c.editor.mode = Mode::Search(Box::new(search));
    Ok(())
}

/// 何も打っていなければ、前に検索した文字を使う。
fn repeat(c: &mut Context<'_>, direction: Direction) -> CommandResult {
    let (last, last_regexp) = c.editor.features.last_search.clone();
    let Some(search) = c.editor.mode.search_mut() else { return Ok(()) };
    if search.query.is_empty() {
        search.direction = direction;
        if last_regexp == search.regexp {
            c.editor.set_query(last);
        }
        return Ok(());
    }
    c.editor.with_search(|search, buffer| search.next(buffer, direction));
    Ok(())
}

impl Editor {
    pub(crate) fn extend_search(&mut self, more: &str) {
        if let Some(search) = self.mode.search() {
            self.set_query(format!("{}{more}", search.query));
        }
    }

    /// 本文の改行は `\n` だけなので、探す文字もそろえる。
    fn set_query(&mut self, query: String) {
        let query = normalize_newlines(query);
        self.with_search(|search, buffer| search.set_query(buffer, query));
    }

    /// 検索を進め、一致した所へ動く。
    fn with_search(&mut self, step: impl FnOnce(&mut Search, &mut Buffer)) {
        let Some(mut search) = self.mode.take_search() else { return };
        let mut doc = self.doc();
        step(&mut search, doc.buffer);
        // 見つからない間は動かない。文字を消し切ったら始めた所へ戻る
        let at = if search.query.is_empty() { Some(search.origin.at()) } else { search.cursor() };
        if let Some(at) = at {
            doc.set_cursor(at);
        }
        self.mode = Mode::Search(Box::new(search));
    }

    /// 検索を終え、始めた所をマークに残す。
    pub(crate) fn finish_search(&mut self) {
        let Some(search) = self.mode.take_search() else { return };
        if !search.query.is_empty() {
            self.features.last_search = (search.query, search.regexp);
        }
        let doc = self.doc();
        let origin = search.origin.at();
        if doc.cursor() != origin && !doc.view.is_mark_active() {
            doc.view.push_mark(origin);
        }
    }
}

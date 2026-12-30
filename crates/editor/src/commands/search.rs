use text::Direction;

use super::{NONE, TRANSPARENT};
use crate::command::{CommandResult, CommandSpec, Context};
use crate::editor::Editor;
use crate::search::Search;

pub(super) const COMMANDS: &[CommandSpec] = &[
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
    CommandSpec::new("isearch-repeat-forward", "Go to the next match", TRANSPARENT, |c| {
        repeat(c, Direction::Forward)
    }),
    CommandSpec::new("isearch-repeat-backward", "Go to the previous match", TRANSPARENT, |c| {
        repeat(c, Direction::Backward)
    }),
    CommandSpec::new(
        "isearch-delete-char",
        "Delete the last character of the search string",
        TRANSPARENT,
        |c| {
            let query = c.editor.search.as_ref().map(|s| s.query.clone()).unwrap_or_default();
            let mut chars = query.chars();
            chars.next_back();
            c.editor.set_query(chars.as_str().to_owned());
            Ok(())
        },
    ),
    CommandSpec::new("isearch-yank-word", "Add the next word to the search string", TRANSPARENT, |c| {
        let doc = c.doc();
        let end = doc.text().next_word_end(doc.cursor());
        let word = doc.text().slice(doc.cursor()..end).into_owned();
        c.editor.extend_search(&word);
        Ok(())
    }),
    CommandSpec::new("isearch-yank-kill", "Add the last kill to the search string", TRANSPARENT, |c| {
        let kill = c.host.clipboard().or(c.editor.kill_ring.current().map(str::to_owned));
        c.editor.extend_search(&kill.ok_or("Kill ring is empty")?);
        Ok(())
    }),
    CommandSpec::new("isearch-exit", "End the search here", TRANSPARENT, |c| {
        c.editor.finish_search();
        Ok(())
    }),
    CommandSpec::new("isearch-abort", "End the search and go back", TRANSPARENT, |c| {
        if let Some(search) = c.editor.search.take() {
            c.doc().set_cursor(search.origin);
        }
        Err("Quit".into())
    }),
];

fn start(c: &mut Context<'_>, direction: Direction, regexp: bool) -> CommandResult {
    let origin = c.doc().cursor();
    let case_sensitive = c.editor.options.case_sensitive_search;
    c.editor.search = Some(Search::new(origin, direction, regexp, case_sensitive));
    Ok(())
}

/// 何も打っていなければ、前に検索した文字を使う。
fn repeat(c: &mut Context<'_>, direction: Direction) -> CommandResult {
    let text = c.doc().text().clone();
    let (last, last_regexp) = c.editor.last_search.clone();
    let Some(search) = &mut c.editor.search else { return Ok(()) };
    if search.query.is_empty() {
        search.direction = direction;
        if last_regexp == search.regexp {
            c.editor.set_query(last);
        }
        return Ok(());
    }
    search.next(&text, direction);
    c.editor.go_to_match();
    Ok(())
}

impl Editor {
    pub(crate) fn extend_search(&mut self, more: &str) {
        if let Some(search) = &self.search {
            self.set_query(format!("{}{more}", search.query));
        }
    }

    fn set_query(&mut self, query: String) {
        let text = self.doc().text().clone();
        if let Some(search) = &mut self.search {
            search.set_query(&text, query);
            self.go_to_match();
        }
    }

    fn go_to_match(&mut self) {
        let Some(search) = &self.search else { return };
        // 見つからない間は動かない。文字を消し切ったら始めた所へ戻る
        let at = if search.query.is_empty() { Some(search.origin) } else { search.cursor() };
        if let Some(at) = at {
            self.doc().set_cursor(at);
        }
    }

    /// 検索を終え、始めた所をマークに残す。
    pub(crate) fn finish_search(&mut self) {
        let Some(search) = self.search.take() else { return };
        if !search.query.is_empty() {
            self.last_search = (search.query, search.regexp);
        }
        let doc = self.doc();
        if doc.cursor() != search.origin && !doc.view.is_mark_active() {
            doc.view.push_mark(search.origin);
        }
    }
}

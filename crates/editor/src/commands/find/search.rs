use constants::migemo::PATIENCE;
use text::{Direction, grapheme_start, literally, normalize_newlines};

use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::{INTERNAL, NONE};
use crate::editor::Editor;
use crate::input::mode::Mode;
use crate::model::buffer::Buffer;
use crate::search::isearch::{Search, is_for_migemo};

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
            let mut query = c.editor.mode.search().map(|s| s.query.clone()).unwrap_or_default();
            query.truncate(grapheme_start(&query, query.len().saturating_sub(1)));
            c.editor.set_query(query);
            Ok(())
        },
    ),
    CommandSpec::new("isearch-yank-word", "Add the next word to the search string", INTERNAL, |c| {
        c.editor.settle_search();
        // 後ろ向きでは、カーソルは一致の始まりにある
        let found = c.editor.mode.search().and_then(|s| s.at());
        let doc = c.doc();
        let start = found.map_or(doc.cursor(), |found| found.end);
        let word = doc.text().slice(start..doc.text().next_word_end(start)).into_owned();
        c.editor.add_to_search(&word);
        Ok(())
    }),
    CommandSpec::new("isearch-yank-kill", "Add the last kill to the search string", INTERNAL, |c| {
        c.import_kill();
        let kill = c.editor.kill_ring.current().ok_or("Kill ring is empty")?.text.clone();
        c.editor.add_to_search(&kill);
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
    let is_japanese = !regexp && is_for_migemo(doc.text());
    let settings = c.editor.settings();
    let (case_sensitive, is_migemo) = (settings.case_sensitive_search, settings.migemo_search && is_japanese);
    let mut search = Search::new(origin, direction, regexp, case_sensitive);
    search.is_migemo = is_migemo;
    c.editor.mode = Mode::Search(Box::new(search));
    Ok(())
}

/// 何も打っていなければ、前に検索した文字を使う。
fn repeat(c: &mut Context<'_>, direction: Direction) -> CommandResult {
    c.editor.settle_search();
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
    /// 本文などから取ったものを、その文字のまま探すように足す。
    fn add_to_search(&mut self, found: &str) {
        let is_regexp = self.mode.search().is_some_and(|search| search.regexp);
        self.extend_search(&if is_regexp { literally(found) } else { found.to_owned() });
    }

    pub(crate) fn extend_search(&mut self, more: &str) {
        if let Some(search) = self.mode.search() {
            self.set_query(format!("{}{more}", search.query));
        }
    }

    /// 本文の改行は `\n` だけなので、探す文字もそろえる。
    fn set_query(&mut self, query: String) {
        let query = normalize_newlines(query);
        self.drop_wait();
        let Some(read) = self.mode.search().and_then(|search| search.read(&query)) else {
            return self.with_search(|search, buffer| search.set_query(buffer, query));
        };
        let key = read.key();
        let known = key.as_deref().and_then(|key| self.features.candidates.recall(key));
        let is_asked = known.is_none() && key.is_some_and(|key| self.ask_candidates(&key));
        // ひらがなは、打ち終えた語がまとめて届く。先にかなだけで探すと、行き過ぎてから戻ることになる
        if is_asked && read.is_kana() {
            let timer = self.wait(PATIENCE, |e, answer, _| {
                if e.mode.search().is_some_and(|search| search.waiting == Some(answer.request)) {
                    e.settle_search();
                }
            });
            if let Some(search) = self.mode.search_mut() {
                (search.query, search.waiting) = (query, Some(timer));
            }
            return;
        }
        let words = read.needles(&known.unwrap_or_default());
        self.with_search(|search, buffer| search.set_words(buffer, query, &words));
    }

    /// 候補を待っていたなら、待つのをやめて、そのことを返す。
    fn drop_wait(&mut self) -> bool {
        let timer = self.mode.search_mut().and_then(|search| search.waiting.take());
        timer.inspect(|timer| self.cancel(*timer)).is_some()
    }

    /// 候補を待っていたなら、今あるものだけで探す。
    pub(crate) fn settle_search(&mut self) {
        if !self.drop_wait() {
            return;
        }
        let Some((query, read)) = self.mode.search().and_then(|s| Some((s.query.clone(), s.read(&s.query)?)))
        else {
            return;
        };
        let known = read.key().and_then(|key| self.features.candidates.recall(&key));
        let words = read.needles(&known.unwrap_or_default());
        self.with_search(|search, buffer| search.set_words(buffer, query, &words));
    }

    /// 今の問いの読みか。
    fn is_searching_for(&self, key: &str) -> bool {
        let read = self.mode.search().and_then(|search| search.read(&search.query));
        read.and_then(|read| read.key()).as_deref() == Some(key)
    }

    /// `key` の候補が届いた。
    pub(super) fn candidates_arrived(&mut self, key: &str) {
        if !self.is_searching_for(key) {
            return;
        }
        if self.mode.search().is_some_and(|search| search.waiting.is_some()) {
            return self.settle_search();
        }
        let Some(read) = self.mode.search().and_then(|search| search.read(&search.query)) else { return };
        let words = read.needles(&self.features.candidates.recall(key).unwrap_or_default());
        self.with_search(|search, buffer| search.learn(buffer, &words));
    }

    /// `key` の候補は、届かないまま終わった。まだ要るなら、頼み直す。
    pub(super) fn candidates_lost(&mut self, key: &str) {
        if self.is_searching_for(key) && !self.ask_candidates(key) {
            self.settle_search();
        }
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
        self.settle_search();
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

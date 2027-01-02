//! 依頼を書く所。

use std::ops::Range;
use std::path::{Path, PathBuf};

use ::agent::{Queued, names_in};

use super::conversation::Conversation;
use super::launch::{TRUST, subject, trusted};
use super::mention::mention_of;
use super::{NOT_RUNNING, PANEL, SEND};
use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::NONE;
use crate::commands::prompt::yes_or_no;
use crate::editor::Editor;
use crate::environment::{Environment, paths};
use crate::model::buffer::BufferId;
use crate::model::undo::EditKind;

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new(SEND, "Send what is written to the coding agent", NONE, send)
        .args(&[
            TRUST,
            yes_or_no(|ask| {
                let names = ask.editor.names(&ask.editor.modified_for_agent());
                format!("Save {names} first, so that the agent sees the changes? (y or n) ")
            })
            .needed(|ask| {
                let e = ask.editor;
                let is_refused = ask.args.first().is_some_and(|a| a == "n");
                !is_refused && !e.composed().trim().is_empty() && !e.modified_for_agent().is_empty()
            }),
        ])
        .subject(|e| subject(e, SEND))
        // 断られるなら、信頼してよいかや、保存するかを尋ねる前に
        .requires(|e| {
            let agents = &e.features.agent;
            if e.is_agent_running() || e.composed().trim().is_empty() {
                return Ok(());
            }
            agents.to_pause(agents.current().map(|agent| agent.shown)).map(|_| ())
        }),
    CommandSpec::new("agent-previous-message", "Bring back the message sent before", NONE, |c| recall(c, -1)),
    CommandSpec::new("agent-next-message", "Bring back the message sent after", NONE, |c| recall(c, 1)),
    CommandSpec::new(
        "agent-add-context",
        "Add the region or the file to the message for the coding agent",
        NONE,
        add_context,
    ),
];

/// 依頼に名前を足したファイル。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Added {
    /// 名前を変えると、付いて行く。
    path: PathBuf,
    /// 依頼に書いた形。
    written: String,
    /// `@` で始まる形か。
    is_mention: bool,
}

fn send(c: &mut Context<'_>) -> CommandResult {
    if c.editor.composed().trim().is_empty() {
        return Err("Type a message first".into());
    }
    let launch = if c.editor.is_agent_running() { None } else { Some(trusted(c)?) };
    let failures = c.editor.files.failures;
    let is_saving = c.arg(1) == "y";
    if is_saving {
        let modified = c.editor.modified_for_agent();
        c.editor.save_buffers(&modified)?;
    }
    launch.map_or(Ok(()), |launch| c.editor.start_agent(launch))?;
    // 書いた後に、ファイルの名前が変わったかもしれない
    let now = c.editor.features.agent.current().and_then(|a| Some((a.shown, a.dir()?.to_owned())));
    let added = now.map(|(id, dir)| c.editor.rename_added(id, &dir)).unwrap_or_default();
    let text = c.editor.composed();
    let agent = c.editor.features.agent.current_mut().ok_or(NOT_RUNNING)?;
    agent.sent.push(&text);
    let id = agent.talk.enqueue(text);
    agent.waiting.push((id, added));
    if is_saving {
        agent.saves.push((id, failures));
    }
    agent.version += 1;
    let now = agent.shown;
    c.editor.compose(now, "");
    // 読み返していても、送ったら続きを見せる
    c.editor.show_end_of_talk();
    Ok(())
}

fn recall(c: &mut Context<'_>, direction: isize) -> CommandResult {
    let typed = c.editor.composed();
    let agent = c.editor.features.agent.current_mut().ok_or(NOT_RUNNING)?;
    let (text, now) = (agent.sent.recall(typed, direction)?, agent.shown);
    c.editor.compose(now, &text);
    Ok(())
}

/// 選んでいる所か、ファイルの名前を書き足す。エージェントが読めないものは、中身を書く。
fn add_context(c: &mut Context<'_>) -> CommandResult {
    let e = &mut *c.editor;
    let (view, dir) = (e.windows.target_view(), e.agent_dir()?);
    let buffer = &e.buffers[view.buffer];
    let text = buffer.text();
    let region = view.region(text).filter(|r| !r.is_empty());
    let name = buffer.path.as_ref().map(|path| e.name_for_agent(path, &dir));
    let named = buffer.path.clone().zip(name.clone());
    let added = match (name, region) {
        (None, None) => return Err("Select some text first: this buffer has no file".into()),
        (Some(name), None) => name,
        (name, Some(region)) => {
            let last = if text.line_start(text.line_of(region.end)) == region.end {
                region.end - 1
            } else {
                region.end
            };
            let lines = [region.start, last.max(region.start)].map(|at| text.line_of(at) + 1);
            let name = name.unwrap_or_else(|| buffer.name.clone());
            let chosen = e.chosen(view)?;
            // 中身に同じ囲みがあっても、終わりと読まれない長さにする
            let ticks = chosen.split(|c| c != '`').map(str::len).max().unwrap_or(0).max(2) + 1;
            let fence = "`".repeat(ticks);
            format!("{name}:{}-{}\n{fence}\n{}\n{fence}", lines[0], lines[1], chosen.trim_end_matches('\n'))
        }
    };
    if !e.features.panels.is_shown(&PANEL) {
        e.open_panel(&PANEL);
    }
    if let Some((agent, (path, written))) = e.features.agent.current_mut().zip(named) {
        agent.add(Added { path, written, is_mention: false }, dir);
    }
    let Some(now) = e.features.agent.current().map(|agent| agent.shown) else { return Ok(()) };
    let before = e.composed_in(now);
    let gap = if before.is_empty() || before.ends_with('\n') { "" } else { "\n" };
    e.compose(now, &format!("{before}{gap}{added}\n"));
    let composer = e.features.agent.current().and_then(|a| e.panel_showing(a.composer));
    composer.into_iter().for_each(|window| e.windows.select(window));
    Ok(())
}

impl Conversation {
    pub(super) fn add(&mut self, added: Added, dir: PathBuf) {
        self.named_in = Some(dir);
        // 名前を変えた後に、同じ名前の別のファイルができることがある。書いてあるのは、後のもの
        self.added.retain(|known| known.written != added.written);
        self.added.push(added);
    }

    /// ファイルかフォルダの名前が変わった。足したファイルは、後を追う。
    pub(in crate::commands) fn files_moved(&mut self, from: &Path, to: &Path, env: &Environment) {
        let waiting = self.waiting.iter_mut().flat_map(|(_, added)| added);
        for added in self.added.iter_mut().chain(waiting) {
            if let Some(path) = paths::moved(&added.path, from, to, env) {
                added.path = path;
            }
        }
    }
}

impl Editor {
    /// `@` で選んだファイルを、`dir` からの名前で依頼に書いた。
    pub(super) fn note_mention(&mut self, path: PathBuf, written: String, dir: PathBuf) {
        if let Some(agent) = self.features.agent.current_mut() {
            agent.add(Added { path, written, is_mention: true }, dir);
        }
    }

    /// 見せている会話に書いてある依頼。
    pub(super) fn composed(&self) -> String {
        self.features.agent.current().map(|agent| self.composed_in(agent.shown)).unwrap_or_default()
    }

    pub(super) fn composed_in(&self, id: BufferId) -> String {
        let composer = self.features.agent.get(id).and_then(|agent| self.buffers.get(agent.composer));
        composer.map(|buffer| buffer.text().to_string()).unwrap_or_default()
    }

    /// 依頼を書き替え、カーソルを終わりに置く。
    pub(super) fn compose(&mut self, id: BufferId, text: &str) {
        let end = self.composed_in(id).len();
        self.rewrite(id, 0..end, text);
    }

    /// 依頼の `range` を書き替え、後に残るものの終わりに、カーソルを置く。書く所を選んでいれば、カーソルは動かさず、undo で戻せる。
    fn rewrite(&mut self, id: BufferId, range: Range<usize>, text: &str) {
        let Some(id) = self.features.agent.get(id).map(|agent| agent.composer) else { return };
        if self.view().buffer == id {
            // 裏からの返事でも書くので、開いているミニバッファには入れない
            let after = self.view().cursor.saturating_sub(range.end);
            let cursor = range.start + text.len() + after;
            return self.pane().replace_to(range, text, EditKind::Paste, cursor);
        }
        let Some(buffer) = self.buffers.get_mut(id) else { return };
        buffer.write_as_owner(&[(range, text)]);
        let end = buffer.text().len();
        buffer.last_point = end;
        let shown = self.windows.place_cursors(id, &self.buffers[id], end);
        self.display.reveals.extend(shown);
    }

    /// まだ送っていない依頼を、書く所に戻す。あったなら真。
    pub(super) fn unqueue_all(&mut self, id: BufferId) -> bool {
        let Some(agent) = self.features.agent.get_mut(id) else { return false };
        agent.saves.clear();
        let queued: Vec<_> = std::iter::from_fn(|| agent.talk.dequeue()).collect();
        let had_some = !queued.is_empty();
        self.give_back(id, queued);
        had_some
    }

    /// 送るのをやめた依頼を、書きかけのものの前に戻す。
    pub(super) fn give_back(&mut self, id: BufferId, taken: Vec<Queued>) {
        let (texts, added): (Vec<_>, Vec<_>) =
            taken.into_iter().map(|one| self.with_names_now(id, one)).unzip();
        self.put_before(id, texts);
        let dir = self.features.agent.get(id).and_then(|agent| agent.dir().map(Path::to_owned));
        if let Some((agent, dir)) = self.features.agent.get_mut(id).zip(dir) {
            added.into_iter().flatten().for_each(|one| agent.add(one, dir.clone()));
        }
    }

    pub(super) fn put_before(&mut self, id: BufferId, texts: Vec<String>) {
        let Some(agent) = self.features.agent.get_mut(id).filter(|_| !texts.is_empty()) else { return };
        agent.version += 1;
        let gap = if self.composed_in(id).is_empty() { "" } else { "\n\n" };
        // 書きかけは動かさない。名前を選んでいる途中のことがある
        self.rewrite(id, 0..0, &(texts.join("\n\n") + gap));
    }

    /// 依頼に書く名前。`dir` の中なら、そこからのパス。
    fn name_for_agent(&self, path: &Path, dir: &Path) -> String {
        let inside = paths::below(path, dir, &self.env);
        inside.as_deref().unwrap_or(path).to_string_lossy().replace('\\', "/")
    }

    /// 書きかけに足した名前を、`dir` で始める相手にも同じファイルを指すように書き直す。返すのは、書きかけに残っている名前。
    pub(super) fn rename_added(&mut self, id: BufferId, dir: &Path) -> Vec<Added> {
        let Some(agent) = self.features.agent.get(id) else { return Vec::new() };
        let before = self.composed_in(id);
        let (text, named) = self.named_from(&before, &agent.added, dir);
        if let Some(agent) = self.features.agent.get_mut(id) {
            agent.added.clone_from(&named);
        }
        if text != before {
            self.compose(id, &text);
        }
        named
    }

    /// 待たせるのをやめた依頼を、足したファイルの今の名前で書き直す。待つ間に変わったかもしれない。
    pub(super) fn with_names_now(&mut self, id: BufferId, taken: Queued) -> (String, Vec<Added>) {
        let Some(agent) = self.features.agent.get_mut(id) else { return (taken.text, Vec::new()) };
        let at = agent.waiting.iter().position(|(waiting, _)| *waiting == taken.id);
        let added = at.map(|at| agent.waiting.remove(at).1).unwrap_or_default();
        match agent.dir().map(Path::to_owned) {
            Some(dir) => self.named_from(&taken.text, &added, &dir),
            None => (taken.text, added),
        }
    }

    /// `before` の中の `added` の名前を、`dir` からの今の名前に替えた文と、その中にあった名前。
    fn named_from(&self, before: &str, added: &[Added], dir: &Path) -> (String, Vec<Added>) {
        let (mut named, mut places) = (Vec::new(), Vec::new());
        for added in added {
            let found: Vec<_> = names_in(before, &added.written).collect();
            if !found.is_empty() {
                let name = self.name_for_agent(&added.path, dir);
                let written = if added.is_mention { mention_of(&name) } else { name };
                places.extend(found.into_iter().map(|at| (at, written.clone())));
                named.push(Added { written, ..added.clone() });
            }
        }
        // 短い名前が、長い名前の中にあることがある
        places.sort_by_key(|(at, _)| (at.start, std::cmp::Reverse(at.end)));
        let (mut text, mut from) = (String::new(), 0);
        for (at, new) in places {
            if at.start >= from {
                text += &before[from..at.start];
                text += &new;
                from = at.end;
            }
        }
        text += &before[from..];
        (text, named)
    }

    /// 依頼に、足したファイルの名前が残っている。
    pub(super) fn names_added_file(&self) -> bool {
        let (text, agent) = (self.composed(), self.features.agent.current());
        agent.is_some_and(|a| a.added.iter().any(|one| names_in(&text, &one.written).next().is_some()))
    }

    /// 書き換えて保存していない、エージェントが読みそうなファイル。仕事をするフォルダにあるものと、依頼に名前を書いたもの。
    pub(super) fn modified_for_agent(&self) -> Vec<BufferId> {
        let mut all = self.agent_dir().map_or(Vec::new(), |dir| self.modified_below(&dir));
        let (modified, text) = (self.modified(), self.composed());
        let added = self.features.agent.current().map_or(&[][..], |agent| &agent.added);
        for Added { path, written, .. } in added {
            let is_new = self.buffer_visiting(path).filter(|id| !all.contains(id) && modified.contains(id));
            all.extend(is_new.filter(|_| names_in(&text, written).next().is_some()));
        }
        all
    }
}

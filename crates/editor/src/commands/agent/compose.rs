//! 依頼を書く所。

use std::path::Path;

use ::agent::names_in;

use super::launch::{TRUST, subject, trusted};
use super::{NOT_RUNNING, PANEL, SEND};
use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::NONE;
use crate::commands::prompt::yes_or_no;
use crate::editor::Editor;
use crate::environment::paths;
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
        .subject(|e| subject(e, SEND)),
    CommandSpec::new("agent-previous-message", "Bring back the message sent before", NONE, |c| recall(c, -1)),
    CommandSpec::new("agent-next-message", "Bring back the message sent after", NONE, |c| recall(c, 1)),
    CommandSpec::new(
        "agent-add-context",
        "Add the region or the file to the message for the coding agent",
        NONE,
        add_context,
    ),
];

fn send(c: &mut Context<'_>) -> CommandResult {
    let text = c.editor.composed();
    if text.trim().is_empty() {
        return Err("Type a message first".into());
    }
    let launch = if c.editor.is_agent_running() { None } else { Some(trusted(c)?) };
    let failures = c.editor.files.failures;
    let is_saving = c.arg(1) == "y";
    if is_saving {
        let modified = c.editor.modified_for_agent();
        c.editor.save_buffers(&modified)?;
    }
    // 断られることは、起こす前に済ませる
    launch.into_iter().for_each(|launch| c.editor.start_agent(launch));
    let agent = c.editor.features.agent.as_mut().ok_or(NOT_RUNNING)?;
    agent.sent.push(&text);
    let id = agent.talk.enqueue(text);
    if is_saving {
        agent.saves.push((id, failures));
    }
    agent.version += 1;
    c.editor.compose("");
    // 読み返していても、送ったら続きを見せる
    c.editor.show_end_of_talk();
    Ok(())
}

fn recall(c: &mut Context<'_>, direction: isize) -> CommandResult {
    let typed = c.editor.composed();
    let agent = c.editor.features.agent.as_mut().ok_or(NOT_RUNNING)?;
    let text = agent.sent.recall(typed, direction)?;
    c.editor.compose(&text);
    Ok(())
}

/// 選んでいる所か、ファイルの名前を書き足す。エージェントが読めないものは、中身を書く。
fn add_context(c: &mut Context<'_>) -> CommandResult {
    let e = &mut *c.editor;
    let (view, dir) = (e.windows.target_view(), e.agent_dir()?);
    let id = view.buffer;
    let buffer = &e.buffers[view.buffer];
    let text = buffer.text();
    let region = view.region(text).filter(|r| !r.is_empty());
    let name = buffer.path.as_ref().map(|path| e.name_for_agent(path, &dir));
    let named = name.clone();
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
    if let Some((agent, name)) = e.features.agent.as_mut().zip(named) {
        agent.named_in = Some(dir);
        if !agent.added.contains(&(id, name.clone())) {
            agent.added.push((id, name));
        }
    }
    let before = e.composed();
    let gap = if before.is_empty() || before.ends_with('\n') { "" } else { "\n" };
    e.compose(&format!("{before}{gap}{added}\n"));
    let composer = e.features.agent.as_ref().and_then(|a| e.panel_showing(a.composer));
    composer.into_iter().for_each(|window| e.windows.select(window));
    Ok(())
}

impl Editor {
    fn composer(&self) -> Option<BufferId> {
        self.features.agent.as_ref().map(|a| a.composer)
    }

    /// 書いてある依頼。
    pub(super) fn composed(&self) -> String {
        self.composer().and_then(|id| self.buffers.get(id)).map(|b| b.text().to_string()).unwrap_or_default()
    }

    /// 依頼を書き替え、カーソルを終わりに置く。書く所を選んでいれば、undo で戻せる。
    fn compose(&mut self, text: &str) {
        let Some(id) = self.composer() else { return };
        if self.view().buffer == id {
            // 裏からの返事でも書くので、開いているミニバッファには入れない
            let mut doc = self.pane();
            let all = 0..doc.len();
            return doc.replace_to(all, text, EditKind::Paste, text.len());
        }
        let Some(buffer) = self.buffers.get_mut(id) else { return };
        buffer.write_as_owner(&[(0..buffer.text().len(), text)]);
        buffer.last_point = text.len();
        let shown = self.windows.place_cursors(id, &self.buffers[id], text.len());
        self.display.reveals.extend(shown);
    }

    /// まだ送っていない依頼を、書く所に戻す。あったなら真。
    pub(super) fn unqueue_all(&mut self) -> bool {
        let Some(agent) = &mut self.features.agent else { return false };
        agent.saves.clear();
        let queued: Vec<_> = std::iter::from_fn(|| agent.talk.dequeue()).collect();
        let had_some = !queued.is_empty();
        self.give_back(queued);
        had_some
    }

    /// 送るのをやめた依頼を、書きかけのものの前に戻す。
    pub(super) fn give_back(&mut self, texts: Vec<String>) {
        let Some(agent) = self.features.agent.as_mut().filter(|_| !texts.is_empty()) else { return };
        agent.version += 1;
        let typed = Some(self.composed()).filter(|typed| !typed.is_empty());
        let all: Vec<_> = texts.into_iter().chain(typed).collect();
        self.compose(&all.join("\n\n"));
    }

    /// 依頼に書く名前。`dir` の中なら、そこからのパス。
    fn name_for_agent(&self, path: &Path, dir: &Path) -> String {
        let inside = paths::below(path, dir, &self.env);
        inside.as_deref().unwrap_or(path).to_string_lossy().replace('\\', "/")
    }

    /// 依頼に足した名前を、`dir` で始める相手にも同じファイルを指すように書き直す。
    pub(super) fn rename_added(&mut self, dir: &Path) {
        let Some(agent) = &self.features.agent else { return };
        let before = self.composed();
        let (mut named, mut places) = (Vec::new(), Vec::new());
        for (id, old) in &agent.added {
            let path = self.buffers.get(*id).and_then(|buffer| buffer.path.as_ref());
            let found: Vec<_> = names_in(&before, old).collect();
            if let Some(path) = path.filter(|_| !found.is_empty()) {
                let new = self.name_for_agent(path, dir);
                places.extend(found.into_iter().map(|at| (at, new.clone())));
                named.push((*id, new));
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
        if let Some(agent) = &mut self.features.agent {
            agent.added = named;
        }
        if text != before {
            self.compose(&text);
        }
    }

    /// 依頼が空か。打つたびに見るので、写さない。
    pub(super) fn is_composer_blank(&self) -> bool {
        let text = self.composer().and_then(|id| self.buffers.get(id)).map(|buffer| buffer.text());
        text.is_none_or(|text| text.chunks(0..text.len()).all(|chunk| chunk.trim().is_empty()))
    }

    /// 書き換えて保存していない、エージェントが読みそうなファイル。仕事をするフォルダにあるものと、依頼に名前を書いたもの。
    pub(super) fn modified_for_agent(&self) -> Vec<BufferId> {
        let mut all = self.agent_dir().map_or(Vec::new(), |dir| self.modified_below(&dir));
        let (modified, text) = (self.modified(), self.composed());
        let added = self.features.agent.as_ref().map_or(&[][..], |agent| &agent.added);
        for (id, name) in added {
            if !all.contains(id) && modified.contains(id) && names_in(&text, name).next().is_some() {
                all.push(*id);
            }
        }
        all
    }
}

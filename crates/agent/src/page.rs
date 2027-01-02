//! 会話を、文書の木にする。

use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};

use constants::agent::{CLOSED_DIFF_LINES, EDITED_MAX, OPEN_LINES};
use document::{Block, Content, Document, Item, Rich};
use style::Face;

use crate::changes::cut;
use crate::{
    Change, Entry, Place, Press, Speaker, State, StepState, Talk, Tool, ToolContent, ToolKind, ToolState,
    visible,
};

const SHARED: &str = "Another conversation is open in this folder. If both change the same file, one can silently \
    overwrite the other, and Git commands can fail while the other is using Git (index.lock).";

/// まだ何も話していないときに教える、ほかのキー。
const HINTS: &str = "@ adds the name of a file, and C-c I the file or the region being viewed. C-c C-l opens a past conversation.";

/// Markdown を読む所。
type Read<'a> = &'a dyn Fn(&str) -> Document;

pub fn document(talk: &Talk, read: Read<'_>) -> Document {
    let mut page = Page { talk, read, blocks: Vec::new() };
    for (i, item) in talk.entries.iter().enumerate().take(talk.shown()) {
        // 畳んだときと開いたときのほかは、項目だけで決まる
        let drawn = item.drawn[usize::from(talk.is_folded(i))].get_or_init(|| {
            let mut one = Page { talk, read, blocks: Vec::new() };
            one.entry(i, &item.entry);
            one.blocks
        });
        page.blocks.extend_from_slice(drawn);
    }
    page.plan();
    page.sign_in();
    page.queue();
    page.state();
    // 何も話していないかは、上で見る。フォルダの行は、話したうちに入らない
    let folder = (!talk.folder.is_empty()).then(|| format!("Works in {}", one_line(&talk.folder)));
    let caution = talk.shares_folder.then(|| SHARED.to_owned());
    page.blocks.splice(0..0, folder.into_iter().chain(caution).map(|line| Block::new(0, quiet(&line))));
    Document { blocks: page.blocks }
}

struct Page<'a> {
    talk: &'a Talk,
    read: Read<'a>,
    blocks: Vec<Block>,
}

/// 飾りとリンクを足しながら作る 1 行。
#[derive(Default)]
struct Line(Rich);

impl Line {
    fn text(mut self, text: &str, face: Option<Face>) -> Self {
        let start = self.0.text.len();
        self.0.text.push_str(text);
        self.0.spans.extend(face.map(|face| (start..self.0.text.len(), face)));
        self
    }

    fn press(self, text: &str, press: &Press) -> Self {
        let start = self.0.text.len();
        self.text(text, Some(Face::Link)).press_since(start, press)
    }

    /// `start` から後ろに足したものを、押せるようにする。前後の空白は含めない。
    fn press_since(mut self, start: usize, press: &Press) -> Self {
        let added = &self.0.text[start..];
        let start = start + added.len() - added.trim_start().len();
        let end = start + added.trim().len();
        if start < end {
            self.0.links.push((start..end, press.to_link()));
        }
        self
    }

    fn block(self) -> Content {
        Content::Paragraph(self.0)
    }
}

fn quiet(text: &str) -> Content {
    Line::default().text(text, Some(Face::Comment)).block()
}

/// 名前を 1 行に収める。
pub fn one_line(text: &str) -> String {
    visible(&text.split_whitespace().collect::<Vec<_>>().join(" ")).into_owned()
}

impl Page<'_> {
    fn add(&mut self, content: Content) {
        self.blocks.push(Block::new(0, content));
    }

    fn entry(&mut self, i: usize, entry: &Entry) {
        match entry {
            Entry::Said { who: Speaker::User, text, .. } => {
                let said = Block::new(0, Content::Paragraph(Rich::plain(text.trim_end())));
                self.add(Content::Quote(vec![said]));
            }
            Entry::Said { who: Speaker::Agent, text, .. } => self.read(text),
            Entry::Said { who: Speaker::Thought, text, .. } => self.thought(i, text),
            Entry::Tool(tool) => self.tool(i, tool),
            Entry::Note(text) => self.add(Content::Notice(visible(text).into_owned())),
            Entry::Edited(files) => self.edited(i, files),
        }
    }

    /// エージェントの書いた Markdown。行き先は、押しても編集器への指図にならない形に包む。
    fn read(&mut self, text: &str) {
        let blocks = self.read_blocks(text);
        self.blocks.extend(blocks);
    }

    fn read_blocks(&self, text: &str) -> Vec<Block> {
        let mut document = (self.read)(text);
        document.each_block(&mut |block| {
            // 名前は、別の話のものと重なる。行の番号も、会話の中では意味が無い
            block.ids.clear();
            block.line = 0;
            if let Content::Figure { text, .. } = &mut block.content {
                // 画像を読みに行かせない
                block.content = Content::Paragraph(std::mem::take(text));
            }
            each_rich(&mut block.content, &mut |rich| {
                for (_, to) in &mut rich.links {
                    *to = Press::Link(std::mem::take(to)).to_link();
                }
            });
        });
        document.blocks
    }

    fn thought(&mut self, i: usize, text: &str) {
        let is_folded = self.talk.is_folded(i);
        let line = Line::default().text(if is_folded { "▸ " } else { "▾ " }, Some(Face::Comment));
        self.add(line.press("Thought", &Press::Fold(i)).block());
        if !is_folded {
            let blocks = self.read_blocks(text);
            self.add(Content::Quote(blocks));
        }
    }

    fn tool(&mut self, i: usize, tool: &Tool) {
        let is_folded = self.talk.is_folded(i) && tool.questions.is_empty();
        let (mark, face) = match tool.state {
            ToolState::Waiting => ("○", Face::Comment),
            ToolState::Running => ("●", Face::Modified),
            ToolState::Done => ("✓", Face::Added),
            ToolState::Failed => ("✗", Face::Removed),
        };
        let line = Line::default().text(mark, Some(face)).text(" ", None);
        let line = self.heading(line, tool, &Press::Fold(i));
        // 尋ねていることは、ここから答えまで
        let ids = tool.questions.iter().map(|question| question_name(question.id)).collect();
        self.blocks.push(Block { ids, ..Block::new(0, line.block()) });
        if let Some(command) = tool.command.as_ref().filter(|_| !is_folded) {
            self.code("sh", command);
        }
        // 書き換えなら、違う所を見れば分かる
        let shows = |c: &ToolContent| matches!(c, ToolContent::Change(change) if !change.is_same());
        let is_change = tool.content.iter().any(shows);
        if let Some(input) = tool.input.as_ref().filter(|_| !is_folded && !is_change) {
            self.code("json", input);
        }
        for content in &tool.content {
            match content {
                ToolContent::Change(change) => {
                    // 題の行から開けるので、繰り返さない。2 つ以上あれば、どれの書き換えかを示す
                    let whole = self.talk.root.join(&change.path);
                    let mut places = tool.places.iter().map(|place| self.talk.root.join(&place.path));
                    let is_named = !tool.places.is_empty() && places.all(|place| place == whole);
                    self.change((i, tool), change, is_folded, is_named);
                }
                ToolContent::Text(text) if !is_folded => self.read(&beginning(text)),
                ToolContent::Text(_) => {}
            }
        }
        for question in &tool.questions {
            let mut line = Line::default();
            for (n, answer) in question.answers.iter().enumerate() {
                let press = Press::Answer { question: question.id, answer: answer.id.clone() };
                line = line.text(if n > 0 { "    " } else { "Allow this?  " }, Some(Face::Strong));
                line = line.press(&format!("[{}]", one_line(&answer.name)), &press);
            }
            self.add(line.block());
        }
    }

    /// 番の間に変えたファイル。押すと比べる。コマンドが変えたものは入らないので、すべてを見る所も添える。
    fn edited(&mut self, i: usize, files: &[PathBuf]) {
        let mut line = Line::default().text("Edited with tools: ", Some(Face::Comment));
        for (file, path) in files.iter().take(EDITED_MAX).enumerate() {
            let name = self.place_name(&Place { path: path.clone(), line: None });
            line = line
                .text(if file > 0 { "  " } else { "" }, None)
                .press(&name, &Press::Compare { entry: i, file });
        }
        if files.len() > EDITED_MAX {
            line = line.text(&format!("  and {} more", files.len() - EDITED_MAX), Some(Face::Comment));
        }
        let line = line.text("  · ", Some(Face::Comment));
        self.add(line.press("See all changes in Git", &Press::Changes(i)).block());
    }

    /// 種類と題と、触っているファイル。
    ///
    /// ファイルは必ずここから開ける。題に名前があればその名前を押し、無ければ後ろに足す。題のほかの所を押すと、詳しく見せる。
    fn heading(&self, mut line: Line, tool: &Tool, fold: &Press) -> Line {
        let kind = kind_name(tool.kind);
        let title = one_line(&tool.title);
        // `Read a.rs` のように、同じ動詞で始まる題が多い
        let title = title.strip_prefix(&format!("{kind} ")).unwrap_or(&title);
        let title = if title.is_empty() { "…" } else { title };
        // 題は、エージェントの付けたもの。何をするのかは、下に出すコマンドと書き換えで分かる
        let has_more = !tool.content.is_empty() || tool.command.is_some() || tool.input.is_some();

        let (mut inside, mut after) = (Vec::<(Range<usize>, Press)>::new(), Vec::<(String, Press)>::new());
        let mut known = HashSet::new();
        let is_new = |place: &&Place| known.insert((self.talk.root.join(&place.path), place.line));
        for place in tool.places.iter().filter(is_new) {
            let open = Press::Open { path: place.path.clone(), line: place.line };
            let whole = numbered(&self.talk.root.join(&place.path), place.line);
            let name = self.place_name(place);
            let is_free =
                |at: &Range<usize>| inside.iter().all(|(o, _)| at.end <= o.start || o.end <= at.start);
            let found = names_in(title, &whole).chain(names_in(title, &name)).find(is_free);
            match found {
                Some(at) => inside.push((at, open)),
                None => after.push((name, open)),
            }
        }
        inside.sort_by_key(|(at, _)| at.start);

        let (mut start, mut told) = (line.0.text.len(), 0);
        line = line.text(kind, Some(Face::Strong)).text(" ", None);
        let rest = (title.len()..title.len(), None);
        for (at, open) in inside.into_iter().map(|(at, open)| (at, Some(open))).chain([rest]) {
            line = line.text(&title[told..at.start], has_more.then_some(Face::Link));
            if has_more {
                line = line.press_since(start, fold);
            }
            if let Some(open) = open {
                line = line.press(&title[at.clone()], &open);
            }
            (start, told) = (line.0.text.len(), at.end);
        }
        after.iter().fold(line, |line, (name, open)| line.text("  ", None).press(name, open))
    }

    /// 省かずに見せる。見せないまま、許可を求めない。
    fn code(&mut self, language: &str, text: &str) {
        let text = visible(text).into_owned();
        self.add(Content::Code { language: language.into(), text, spans: Vec::new() });
    }

    /// 書き換えは、畳んでいても初めの方を見せる。何が変わったかは、いつも見えていてほしい。許可を求めている間は、すべてを見せる。
    fn change(&mut self, (i, tool): (usize, &Tool), change: &Change, is_folded: bool, is_named: bool) {
        if change.is_same() {
            // 黙っていると、何を許すのか分からない
            if !is_folded {
                self.add(quiet("Nothing would change"));
            }
            return;
        }
        let shown = match tool.questions.is_empty() {
            false => change.whole(),
            true => change.head(if is_folded { CLOSED_DIFF_LINES } else { OPEN_LINES }),
        };
        let place = Place { path: change.path.clone(), line: None };
        let open = Press::Open { path: change.path.clone(), line: None };
        if !is_named {
            self.add(Line::default().press(&self.place_name(&place), &open).block());
        }
        self.add(Content::Code { language: String::new(), text: shown.text, spans: shown.spans });
        if shown.hidden > 0 {
            let more = format!("… {} more lines", shown.hidden);
            self.add(if is_folded {
                Line::default().press(&more, &Press::Fold(i)).block()
            } else {
                quiet(&more)
            });
        }
    }

    /// 仕事をするフォルダからの名前。
    fn place_name(&self, place: &Place) -> String {
        let inside =
            place.path.strip_prefix(&self.talk.root).ok().filter(|path| !path.as_os_str().is_empty());
        numbered(inside.unwrap_or(&place.path), place.line)
    }

    fn plan(&mut self) {
        if self.talk.plan.iter().all(|step| step.state == StepState::Done) {
            return;
        }
        let item = |step: &crate::Step| {
            let face = match step.state {
                StepState::Waiting => None,
                StepState::Running => Some(Face::Strong),
                StepState::Done => Some(Face::Comment),
            };
            let text = Line::default().text(&one_line(&step.text), face).block();
            Item { line: 0, check: Some(step.state == StepState::Done), blocks: vec![Block::new(0, text)] }
        };
        let items = self.talk.plan.iter().map(item).collect();
        self.add(Line::default().text("Plan", Some(Face::Strong)).block());
        self.add(Content::List { first: None, is_loose: false, items });
    }

    fn sign_in(&mut self) {
        if self.talk.state != State::SigningIn {
            return;
        }
        self.add(Line::default().text("Sign in to go on", Some(Face::Strong)).block());
        // 相手の言葉。編集器の文と見分けられるよう、薄くする
        let reason = one_line(&self.talk.sign_in_reason);
        if !reason.is_empty() {
            self.add(quiet(&reason));
        }
        for method in &self.talk.sign_in {
            let line = Line::default()
                .press(&format!("[{}]", one_line(&method.name)), &Press::SignIn(method.id.clone()));
            self.add(line.text("  ", None).text(&one_line(&method.about), Some(Face::Comment)).block());
        }
        if self.talk.sign_in.is_empty() {
            match self.talk.sign_in_line {
                Some(line) => {
                    self.add(quiet("Run this in a terminal, then press Start again"));
                    self.code("sh", line);
                }
                None => self.add(quiet("Sign in with the agent's own command, then press Start again")),
            }
            self.add(Line::default().press("[Start again]", &Press::StartAgain).block());
        }
    }

    fn queue(&mut self) {
        for queued in self.talk.queue() {
            let line = Line::default().text("Next  ", Some(Face::Comment));
            let line = line.press("[take back]", &Press::Unqueue(queued.id));
            let said = Block::new(0, Content::Paragraph(Rich::plain(queued.text.trim_end())));
            self.add(Content::Quote(vec![Block::new(0, line.block()), said]));
        }
    }

    fn state(&mut self) {
        let is_waiting = self.talk.is_asking();
        match self.talk.state {
            State::Starting if self.talk.is_slow => self.add(quiet(
                "Starting… The first start may take a while to download the agent. C-c C-c to cancel",
            )),
            State::Starting if self.talk.is_loading() => self.add(quiet("Loading the conversation…")),
            State::Starting => self.add(quiet("Starting…")),
            State::Working if is_waiting => self.add(quiet("Waiting for your answer")),
            State::Working => self.add(quiet("Working…")),
            State::Stopping => self.add(quiet("Stopping…")),
            State::Idle if self.blocks.is_empty() => {
                self.add(quiet("Ready. Type below, and press Enter to send."));
                self.add(quiet(HINTS));
            }
            State::Over if self.blocks.is_empty() => {
                self.add(quiet("Not running. Send a message to start the agent."));
                self.add(quiet(HINTS));
            }
            State::SigningIn | State::Idle | State::Over => {}
        }
    }
}

/// 文書の中の、問いの始まりに付ける名前。エージェントの書いた文は、名前を持てない。
pub fn question_name(id: u64) -> String {
    format!("question-{id}")
}

fn numbered(path: &Path, line: Option<usize>) -> String {
    let name = path.to_string_lossy();
    let name = visible(&name);
    line.map_or(name.to_string(), |line| format!("{name}:{}", line.saturating_add(1)))
}

/// 文の中の、`name` の書いてある所。`data.rs` や `sub/a.rs` は `a.rs` ではない。
///
/// 日本語は、空けずに続けて書く。後ろに続く日本語は、名前ではないと見なす。`@` と `"` は、それだけで境目になる。
pub fn names_in<'a>(text: &'a str, name: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
    let goes_on = |c: char| c.is_alphanumeric() || "_-/\\".contains(c);
    let goes_on_after = move |c: char| c.is_ascii() && goes_on(c);
    let is_whole = move |at: &Range<usize>| {
        let mut next = text[at.end..].chars();
        // 名前の後ろの点は、文の終わりのこともある
        let next = next.next().and_then(|c| if c == '.' { next.next() } else { Some(c) });
        let is_cut = !name.starts_with('@') && text[..at.start].ends_with(|c| goes_on(c) || c == '.');
        !is_cut && (name.ends_with('"') || !next.is_some_and(goes_on_after))
    };
    let all = text.match_indices(name).map(|(start, name)| start..start + name.len());
    all.filter(|at| !at.is_empty()).filter(is_whole)
}

/// 長い出力は、初めの方だけを見せる。
fn beginning(text: &str) -> String {
    let mut lines = text.lines();
    let shown: Vec<_> = lines.by_ref().take(OPEN_LINES).map(cut).collect();
    let (shown, hidden) = (shown.join("\n"), lines.count());
    if hidden == 0 { shown } else { format!("{shown}\n\n… {hidden} more lines") }
}

fn kind_name(kind: ToolKind) -> &'static str {
    match kind {
        ToolKind::Read => "Read",
        ToolKind::Edit => "Edit",
        ToolKind::Delete => "Delete",
        ToolKind::Move => "Move",
        ToolKind::Search => "Search",
        ToolKind::Run => "Run",
        ToolKind::Think => "Think",
        ToolKind::Fetch => "Fetch",
        ToolKind::Other => "Tool",
    }
}

fn each_rich(content: &mut Content, visit: &mut dyn FnMut(&mut Rich)) {
    match content {
        Content::Heading { text, .. } | Content::Paragraph(text) | Content::Figure { text, .. } => {
            visit(text)
        }
        Content::Table { rows, .. } => rows.iter_mut().flat_map(|row| &mut row.cells).for_each(visit),
        // 中のかたまりは、それぞれ渡される
        Content::Quote(_) | Content::List { .. } | Content::Group(_) => {}
        Content::Code { .. } | Content::Picture(_) | Content::Notice(_) | Content::Rule => {}
    }
}

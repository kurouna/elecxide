//! 会話を、文書の木にする。

use constants::agent::{CLOSED_DIFF_LINES, OPEN_LINES};
use document::{Block, Content, Document, Item, Rich};
use style::Face;

use crate::changes::cut;
use crate::{
    Change, Entry, Place, Press, Speaker, State, StepState, Talk, Tool, ToolContent, ToolKind, ToolState,
    visible,
};

/// Markdown を読む所。
type Read<'a> = &'a dyn Fn(&str) -> Document;

pub fn document(talk: &Talk, read: Read<'_>) -> Document {
    let mut page = Page { talk, read, blocks: Vec::new() };
    for (i, item) in talk.entries.iter().enumerate() {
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
        let mut line = self.text(text, Some(Face::Link));
        line.0.links.push((start..line.0.text.len(), press.to_link()));
        line
    }

    fn block(self) -> Content {
        Content::Paragraph(self.0)
    }
}

fn quiet(text: &str) -> Content {
    Line::default().text(text, Some(Face::Comment)).block()
}

/// 名前を 1 行に収める。
fn one_line(text: &str) -> String {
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
            Entry::Note(text) => self.add(Content::Notice(text.clone())),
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
        let line = Line::default()
            .text(mark, Some(face))
            .text(&format!(" {} ", kind_name(tool.kind)), Some(Face::Strong));
        let title = one_line(&tool.title);
        // `Read a.rs` のように、同じ動詞で始まる題が多い
        let title = title.strip_prefix(&format!("{} ", kind_name(tool.kind))).unwrap_or(&title);
        let title = if title.is_empty() { "…" } else { title };
        // 題は、エージェントの付けたもの。何をするのかは、下に出すコマンドと書き換えで分かる
        let has_more = !tool.content.is_empty() || tool.command.is_some() || tool.input.is_some();
        let mut line = if has_more { line.press(title, &Press::Fold(i)) } else { line.text(title, None) };
        for place in &tool.places {
            let name = self.place_name(place);
            if !title.contains(&*name) {
                line = line
                    .text("  ", None)
                    .press(&name, &Press::Open { path: place.path.clone(), line: place.line });
            }
        }
        self.add(line.block());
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
                    // 題の行にあれば、繰り返さない
                    let is_named = matches!(&tool.places[..], [place] if place.path == change.path);
                    self.change(i, change, is_folded, is_named);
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

    /// 省かずに見せる。見せないまま、許可を求めない。
    fn code(&mut self, language: &str, text: &str) {
        let text = visible(text).into_owned();
        self.add(Content::Code { language: language.into(), text, spans: Vec::new() });
    }

    /// 書き換えは、畳んでいても初めの方を見せる。何が変わったかは、いつも見えていてほしい。
    fn change(&mut self, i: usize, change: &Change, is_folded: bool, is_named: bool) {
        if change.is_same() {
            // 黙っていると、何を許すのか分からない
            if !is_folded {
                self.add(quiet("Nothing would change"));
            }
            return;
        }
        let shown = change.head(if is_folded { CLOSED_DIFF_LINES } else { OPEN_LINES });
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

    fn place_name(&self, place: &Place) -> String {
        let path = place.path.strip_prefix(&self.talk.root).unwrap_or(&place.path);
        let name = path.to_string_lossy();
        let name = visible(&name);
        place.line.map_or(name.to_string(), |line| format!("{name}:{}", line + 1))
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
        if self.talk.sign_in.is_empty() {
            return;
        }
        self.add(Line::default().text("Sign in to go on", Some(Face::Strong)).block());
        for method in &self.talk.sign_in {
            let line = Line::default()
                .press(&format!("[{}]", one_line(&method.name)), &Press::SignIn(method.id.clone()));
            self.add(line.text("  ", None).text(&one_line(&method.about), Some(Face::Comment)).block());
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
            State::Starting => self.add(quiet("Starting…")),
            State::Working if is_waiting => self.add(quiet("Waiting for your answer")),
            State::Working => self.add(quiet("Working…")),
            State::Stopping => self.add(quiet("Stopping…")),
            State::Idle if self.blocks.is_empty() => {
                self.add(quiet("Ready. Type below, and press Enter to send."))
            }
            State::Over if self.blocks.is_empty() => {
                self.add(quiet("Not running. Send a message to start the agent."))
            }
            State::SigningIn | State::Idle | State::Over => {}
        }
    }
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

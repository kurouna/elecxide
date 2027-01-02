//! 会話の様子と、その見せ方。

mod changes;
mod edited;
mod page;
mod press;
mod talk;
mod visible;

use std::path::PathBuf;

use ::document::{Block, Content, Document, Rich, Sheet, typeset};
use agent::{Answer, AnswerKind, Event, Question, Speaker, Talk, ToolChange, ToolKind, ToolState, document};

pub fn root() -> PathBuf {
    if cfg!(windows) { r"C:\work".into() } else { "/work".into() }
}

pub fn agent_says(text: &str) -> Event {
    Event::Said { who: Speaker::Agent, message: None, text: text.into() }
}

pub fn tool(id: &str, state: ToolState) -> ToolChange {
    ToolChange {
        id: id.into(),
        title: Some(format!("title of {id}")),
        kind: Some(ToolKind::Run),
        state: Some(state),
        ..ToolChange::default()
    }
}

pub fn question(id: u64, tool: ToolChange) -> Question {
    let answer = |id: &str, name: &str, kind| Answer { id: id.into(), name: name.into(), kind };
    Question {
        id,
        tool,
        answers: vec![
            answer("yes", "Allow", AnswerKind::AllowOnce),
            answer("no", "Reject", AnswerKind::RejectOnce),
        ],
    }
}

/// Markdown の代わり。`<行き先>` だけの行は、リンクにする。
pub fn read(text: &str) -> Document {
    let block = |line: &str| {
        let to = line.strip_prefix('<').and_then(|l| l.strip_suffix('>'));
        let links = to.map(|to| (0..line.len(), to.to_owned())).into_iter().collect();
        Block::new(0, Content::Paragraph(Rich { text: line.into(), links, ..Rich::default() }))
    };
    Document { blocks: text.split("\n\n").map(block).collect() }
}

pub fn sheet(talk: &Talk) -> Sheet {
    typeset(&document(talk, &read))
}

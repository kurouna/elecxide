use std::collections::BTreeMap;

use style::Face;

use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Source};
use crate::commands::panels::panel::{self, Body, ListSpec, PanelSpec};
use crate::commands::text::kill;
use crate::commands::text::kill::summary;
use crate::commands::text::rectangle;
use crate::commands::{EDITS, INTERNAL, LAYOUT, NO_REGION, NONE, REGION, TEXT};
use crate::model::buffer::BufferId;
use crate::model::kill_ring::Kill;
use crate::model::listing::{Page, Target};
use crate::model::marker::Marker;
use crate::window::windows::{Configuration, Edge};

#[derive(Clone, Debug)]
enum Register {
    Text(Kill),
    Point { buffer: BufferId, at: Marker },
    Windows(Configuration),
}

#[derive(Debug, Default)]
pub(crate) struct Registers {
    all: BTreeMap<char, Register>,
    /// 中身が変わるたびに増える。
    version: u64,
}

impl Registers {
    /// 消えたバッファの中の位置を忘れる。
    pub fn forget(&mut self, id: BufferId) {
        self.version += 1;
        self.all.retain(|_, r| !matches!(r, Register::Point { buffer, .. } if *buffer == id));
    }
}

pub(in crate::commands) const PANEL: PanelSpec = PanelSpec {
    name: "registers",
    title: "Registers",
    edge: Edge::Right,
    body: Body::List(ListSpec {
        layer: None,
        stamp: |e| {
            // 位置は本文の編集でずれる
            let edited = e.features.registers.all.values().filter_map(|r| match r {
                Register::Point { buffer, .. } => Some(e.buffers.get(*buffer)?.log().seq()),
                _ => None,
            });
            std::iter::once(e.features.registers.version).chain(edited).collect()
        },
        build: |e| {
            let mut page = Page::default();
            for (name, register) in &e.features.registers.all {
                let shown = match register {
                    Register::Text(kill) => summary(&kill.text),
                    Register::Point { buffer, at } => {
                        let buffer = &e.buffers[*buffer];
                        format!("{}:{}", buffer.name, buffer.text().line_of(at.at()) + 1)
                    }
                    Register::Windows(_) => "Window layout".into(),
                };
                let target = Target::Run { name: "use-register", arg: name.to_string() };
                page.line(&format!("{name}  {shown}"), [(0..name.len_utf8(), Face::Keyword)], Some(target));
            }
            page.or_note("No registers yet (C-x r s to save one)")
        },
        follow: panel::STAYS,
    }),
};

const REGISTER: &[ArgSpec] = &[ArgSpec::new(Source::Key, |_| "Register: ".into())];

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("copy-to-register", "Copy the region to a register", REGION, |c| {
        let kill = if c.doc().view.is_rectangle() {
            rectangle::contents(c)?
        } else {
            let doc = c.doc();
            let range = doc.selection().ok_or(NO_REGION)?;
            doc.text().slice(range).into_owned().into()
        };
        c.doc().clear_mark();
        store(c, Register::Text(kill))
    })
    .args(REGISTER),
    CommandSpec::new("point-to-register", "Store the current position in a register", TEXT, |c| {
        let doc = c.doc();
        let point = Register::Point { buffer: doc.view.buffer, at: doc.buffer.marker(doc.view.cursor) };
        store(c, point)
    })
    .args(REGISTER),
    CommandSpec::new(
        "window-configuration-to-register",
        "Store the window layout in a register",
        NONE,
        |c| {
            let windows = Register::Windows(c.editor.windows.configuration());
            store(c, windows)
        },
    )
    .args(REGISTER),
    CommandSpec::new("insert-register", "Insert the text of a register", EDITS, insert).args(REGISTER),
    CommandSpec::new("jump-to-register", "Go to the place or layout in a register", LAYOUT, jump)
        .args(REGISTER),
    CommandSpec::new("browse-registers", "Show or hide the registers", NONE, |c| panel::toggle(c, &PANEL)),
    CommandSpec::new(
        "use-register",
        "Insert or go to what a register holds",
        INTERNAL,
        |c| match register(c)? {
            Register::Text(_) => {
                let spec = c.editor.catalog.get("insert-register").ok_or("No such command")?;
                c.editor.run(spec, None, vec![c.arg(0).to_owned()], c.host);
                Ok(())
            }
            _ => jump(c),
        },
    )
    .args(REGISTER),
];

fn store(c: &mut Context<'_>, value: Register) -> CommandResult {
    let name = c.arg(0).chars().next().ok_or("Type a register")?;
    c.editor.features.registers.version += 1;
    c.editor.features.registers.all.insert(name, value);
    c.echo(format!("Saved to register {name}"));
    Ok(())
}

fn register(c: &Context<'_>) -> Result<Register, String> {
    let name = c.arg(0).chars().next().ok_or("Type a register")?;
    c.editor.features.registers.all.get(&name).cloned().ok_or(format!("Register {name} is empty"))
}

fn insert(c: &mut Context<'_>) -> CommandResult {
    let Register::Text(text) = register(c)? else { return Err("Register does not contain text".into()) };
    c.doc().clear_mark();
    kill::insert(c, &text, 1, false).map(|_| ())
}

fn jump(c: &mut Context<'_>) -> CommandResult {
    match register(c)? {
        Register::Text(_) => return Err("Register does not contain a position or a layout".into()),
        Register::Point { buffer, at } => {
            c.editor.show_buffer(buffer);
            let mut doc = c.doc();
            doc.push_mark();
            doc.set_cursor(at.at());
        }
        Register::Windows(configuration) => c.editor.restore_windows(configuration),
    }
    Ok(())
}

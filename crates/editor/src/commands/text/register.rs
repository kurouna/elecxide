use style::Face;

use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Source};
use crate::commands::panels::panel::{self, Body, ListSpec, PanelSpec};
use crate::commands::text::kill;
use crate::commands::text::kill::summary;
use crate::commands::text::rectangle;
use crate::commands::{EDITS, INTERNAL, LAYOUT, NO_REGION, NONE, REGION, TEXT};
use crate::model::listing::{Page, Spot, Target};
use crate::outside::files::{OpenPlan, OpenUse, Pane};
use crate::outside::registers::Register;
use crate::window::windows::Edge;

pub(in crate::commands) const PANEL: PanelSpec = PanelSpec {
    name: "registers",
    title: "Registers",
    edge: Edge::Right,
    body: Body::List(ListSpec {
        layer: None,
        stamp: |e| e.registers.stamp(&e.buffers),
        build: |e| {
            let mut page = Page::default();
            for (name, register) in e.registers.iter() {
                let shown = match register {
                    Register::Text(kill) => summary(&kill.text),
                    Register::Open { buffer, at, .. } => {
                        let buffer = &e.buffers[*buffer];
                        format!("{}:{}", buffer.name, buffer.text().line_of(at.at()) + 1)
                    }
                    Register::Closed(place) => {
                        format!("{}:{}", place.name(), place.at.line.saturating_add(1))
                    }
                    Register::Windows(arrangement) => {
                        let names: Vec<_> = arrangement.names(&e.buffers).collect();
                        format!("Window layout ({})", names.join(", "))
                    }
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
        let position = c.editor.position();
        store(c, position)
    })
    .args(REGISTER),
    CommandSpec::new(
        "window-configuration-to-register",
        "Store the window layout in a register",
        NONE,
        |c| {
            let windows = Register::Windows(c.editor.arrangement());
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
                c.editor.run_named("insert-register", vec![c.arg(0).to_owned()], c.host);
                Ok(())
            }
            _ => jump(c),
        },
    )
    .args(REGISTER),
];

/// 改行などの名前は、一覧の行を崩し、書き残しても読めない。
fn name(c: &Context<'_>) -> Result<char, String> {
    let name = c.arg(0).chars().next().filter(|c| !c.is_control());
    name.ok_or_else(|| "Type a visible character to name the register".into())
}

fn store(c: &mut Context<'_>, value: Register) -> CommandResult {
    let name = name(c)?;
    let limit = c.editor.store_register(name, value).map(|why| format!(" ({why})")).unwrap_or_default();
    c.echo(format!("Saved to register {name}{limit}"));
    Ok(())
}

fn register(c: &Context<'_>) -> Result<Register, String> {
    let name = name(c)?;
    c.editor.registers.get(name).cloned().ok_or(format!("Register {name} is empty"))
}

fn insert(c: &mut Context<'_>) -> CommandResult {
    let Register::Text(text) = register(c)? else { return Err("Register does not contain text".into()) };
    c.doc().clear_mark();
    kill::insert(c, &text, 1, false).map(|_| ())
}

fn jump(c: &mut Context<'_>) -> CommandResult {
    match register(c)? {
        Register::Text(_) => return Err("Register does not contain a position or a layout".into()),
        Register::Open { buffer, at, .. } => {
            c.editor.show_buffer(buffer);
            let mut doc = c.doc();
            doc.leave_mark();
            doc.set_cursor(at.at());
        }
        Register::Closed(place) => {
            let spot = Some(Spot::Line(place.at.line, place.at.col..place.at.col));
            let usage = OpenUse::Visit { read_only: false, pane: Pane::Here, spot };
            c.editor.start_opening(OpenPlan { path: place.path.into(), usage });
        }
        Register::Windows(arrangement) => c.editor.arrange(arrangement),
    }
    Ok(())
}

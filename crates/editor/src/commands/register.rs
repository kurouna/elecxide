use super::{EDITS, NO_REGION, NONE, REGION, WINDOWS, kill, rectangle};
use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Source};
use crate::model::buffer::BufferId;
use crate::model::kill_ring::Kill;
use crate::model::marker::Marker;
use crate::window::windows::Configuration;

#[derive(Clone, Debug)]
pub(crate) enum Register {
    Text(Kill),
    Point { buffer: BufferId, at: Marker },
    Windows(Configuration),
}

const REGISTER: &[ArgSpec] = &[ArgSpec::new(Source::Key, |_, _| "Register: ".into())];

pub(super) const COMMANDS: &[CommandSpec] = &[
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
    CommandSpec::new("point-to-register", "Store the current position in a register", NONE, |c| {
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
    CommandSpec::new("jump-to-register", "Go to the place or layout in a register", WINDOWS, jump)
        .args(REGISTER),
];

fn store(c: &mut Context<'_>, value: Register) -> CommandResult {
    let name = c.arg(0).chars().next().ok_or("Type a register")?;
    c.editor.registers.insert(name, value);
    c.echo(format!("Saved to register {name}"));
    Ok(())
}

fn register(c: &Context<'_>) -> Result<Register, String> {
    let name = c.arg(0).chars().next().ok_or("Type a register")?;
    c.editor.registers.get(&name).cloned().ok_or(format!("Register {name} is empty"))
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

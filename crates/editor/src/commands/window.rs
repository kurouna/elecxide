use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::{LAYOUT, NONE, TEXT, WINDOWS};
use crate::window::layout::{Axis, Rearrange};

/// 1 回で動かす境目の幅 (重みに対する割合)。
const RESIZE_STEP: f32 = 0.1;

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("split-window-below", "Split the pane into upper and lower", LAYOUT, |c| {
        split(c, Axis::Column)
    }),
    CommandSpec::new("split-window-right", "Split the pane into left and right", LAYOUT, |c| {
        split(c, Axis::Row)
    }),
    CommandSpec::new("delete-window", "Close the pane", WINDOWS, |c| {
        if c.editor.windows.focused_dock().is_some() {
            c.editor.close_panel();
            return Ok(());
        }
        c.editor.remember_point();
        let active = c.editor.windows.target();
        if c.editor.windows.delete(active) { Ok(()) } else { Err("Attempt to delete the sole window".into()) }
    }),
    CommandSpec::new("delete-other-windows", "Close all the other panes", LAYOUT, |c| {
        c.editor.windows.delete_others();
        Ok(())
    }),
    CommandSpec::new("other-window", "Go to the next pane", NONE, |c| {
        c.editor.remember_point();
        let next = c.editor.windows.neighbor(c.count());
        c.editor.windows.select(next);
        Ok(())
    }),
    CommandSpec::new("enlarge-window", "Make the pane taller", LAYOUT, |c| resize(c, Axis::Column, 1.)),
    CommandSpec::new("shrink-window", "Make the pane shorter", LAYOUT, |c| resize(c, Axis::Column, -1.)),
    CommandSpec::new("enlarge-window-horizontally", "Make the pane wider", LAYOUT, |c| {
        resize(c, Axis::Row, 1.)
    }),
    CommandSpec::new("shrink-window-horizontally", "Make the pane narrower", LAYOUT, |c| {
        resize(c, Axis::Row, -1.)
    }),
    CommandSpec::new("balance-windows", "Make all panes the same size", LAYOUT, |c| {
        c.editor.windows.balance();
        Ok(())
    }),
    CommandSpec::new("window-layout-transpose", "Swap rows and columns", LAYOUT, |c| {
        rearrange(c, true, None)
    }),
    CommandSpec::new("window-layout-flip-leftright", "Mirror the layout left to right", LAYOUT, |c| {
        rearrange(c, false, Some(Axis::Row))
    }),
    CommandSpec::new("window-layout-flip-topdown", "Mirror the layout top to bottom", LAYOUT, |c| {
        rearrange(c, false, Some(Axis::Column))
    }),
    CommandSpec::new("window-layout-rotate-clockwise", "Rotate the layout clockwise", LAYOUT, |c| {
        rearrange(c, true, Some(Axis::Column))
    }),
    CommandSpec::new("window-layout-rotate-anticlockwise", "Rotate the layout anticlockwise", LAYOUT, |c| {
        rearrange(c, true, Some(Axis::Row))
    }),
    CommandSpec::new("rotate-windows", "Move each buffer to the next pane", LAYOUT, |c| rotate(c, 1)),
    CommandSpec::new("rotate-windows-back", "Move each buffer to the previous pane", LAYOUT, |c| {
        rotate(c, -1)
    }),
    CommandSpec::new("winner-undo", "Go back to the previous window layout", TEXT, |c| winner(c, true)),
    CommandSpec::new("winner-redo", "Redo the window layout", TEXT, |c| winner(c, false)),
];

fn split(c: &mut Context<'_>, axis: Axis) -> CommandResult {
    c.editor.windows.split(axis);
    Ok(())
}

fn resize(c: &mut Context<'_>, axis: Axis, direction: f32) -> CommandResult {
    let delta = c.count() as f32 * RESIZE_STEP * direction;
    if c.editor.windows.resize(axis, delta) { Ok(()) } else { Err("Cannot resize this window".into()) }
}

fn rearrange(c: &mut Context<'_>, swap: bool, reverse: Option<Axis>) -> CommandResult {
    if c.editor.windows.rearrange(Rearrange { swap, reverse }) {
        Ok(())
    } else {
        Err("Only one window".into())
    }
}

fn rotate(c: &mut Context<'_>, direction: i64) -> CommandResult {
    if c.editor.windows.rotate(c.count() * direction) { Ok(()) } else { Err("Only one window".into()) }
}

fn winner(c: &mut Context<'_>, back: bool) -> CommandResult {
    if c.editor.step_windows(back) {
        Ok(())
    } else {
        Err(if back { "No further window configuration" } else { "No further window configuration to redo" }
            .into())
    }
}

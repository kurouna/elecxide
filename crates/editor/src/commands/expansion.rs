//! 切れて見えない行の全体を、カーソルのそばに折り返して見せる。次に何かを打つまで出しておく。

use constants::ui::{EXPANSION_FRAME, EXPANSION_MARGIN};

use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::TEXT;
use crate::display::fold::{CUT, folded, most_bytes};
use crate::display::frame::Popup;
use crate::editor::Editor;
use crate::model::buffer::BufferId;
use crate::window::layout::WindowId;

pub(super) const COMMANDS: &[CommandSpec] = &[CommandSpec::new(
    "show-line-expansion",
    "Show the whole of the current line, or of the region, near the cursor",
    TEXT,
    toggle,
)];

/// 出しているもの。
#[derive(Debug)]
pub(crate) struct Expansion {
    rows: Vec<String>,
    window: WindowId,
    line: usize,
    /// 見せている本文の版。裏で変わっていれば、もう出さない。
    of: (BufferId, u64),
    /// 出したときの入力の数。変わっていれば、もう出さない。
    typed: u64,
}

fn toggle(c: &mut Context<'_>) -> CommandResult {
    let typed = c.editor.keyboard.typed;
    let line = c.editor.buffer().text().line_of(c.editor.view().cursor());
    let window = c.editor.windows.focus();
    let is_shown = |old: &Expansion| (old.window, old.line, old.typed + 1) == (window, line, typed);
    if c.editor.display.expansion.take().is_some_and(|old| is_shown(&old)) {
        return Ok(());
    }
    let viewport = c.editor.display.viewport;
    // カーソルの上か下の広いほうに、枠の分を空けて収まる段の数。今いる行は隠さない
    let limit = ((((viewport.height / viewport.line_height - 1.) / 2.) - EXPANSION_FRAME) as usize).max(1);
    let digit = c.host.advance("0");
    let width = (viewport.width - digit * EXPANSION_MARGIN).max(digit);
    let text = c.editor.buffer().text();
    let view = c.editor.view();
    let selected = view.region(text).filter(|r| !r.is_empty() && !view.is_rectangle());
    let range = selected.unwrap_or_else(|| text.line_range(line));
    if range.is_empty() {
        return Err("Line is empty".into());
    }
    let end = text.floor(range.end.min(range.start + most_bytes(width, limit, c.host)));
    let shown = text.slice(range.start..end);
    let tab = " ".repeat(c.editor.settings().tab_width);
    let lines = shown.split('\n').map(|line| line.replace('\t', &tab).into());
    let mut rows = folded(lines, width, limit, c.host);
    if end < range.end && rows.last().is_some_and(|last| last != CUT) {
        rows.truncate(limit.saturating_sub(1));
        rows.push(CUT.into());
    }
    let of = (view.buffer, c.editor.buffer().log().seq());
    c.editor.display.expansion = Some(Expansion { rows, window, line, of, typed });
    Ok(())
}

impl Editor {
    /// 切れた印を押した行へ移る。もう居れば、動かない。
    pub(crate) fn go_to_cut(&mut self, line: usize) {
        let mut doc = self.doc();
        let line = line.min(doc.text().line_count() - 1);
        if doc.text().line_of(doc.cursor()) != line {
            let start = doc.text().line_start(line);
            doc.set_cursor(start);
        }
    }

    pub(crate) fn expansion(&self) -> Option<Popup> {
        let shown = self.display.expansion.as_ref()?;
        let now = (self.view().buffer, self.buffer().log().seq());
        (self.mode.is_edit() && shown.typed == self.keyboard.typed && shown.of == now).then(|| Popup {
            items: shown.rows.clone(),
            total: shown.rows.len(),
            ..Popup::default()
        })
    }
}

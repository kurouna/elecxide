//! 違いから違いへ動き、左右を並べて送る。

use super::{NOT_HERE, Top, lines_of};
use crate::command::CommandResult;
use crate::display::Rows;
use crate::editor::Editor;
use crate::model::view::View;
use crate::outside::host::Host;
use crate::window::layout::WindowId;

impl Editor {
    pub(in crate::commands::diff) fn step_difference(&mut self, steps: i64) -> CommandResult {
        let side = self.side_here()?;
        let here = self.difference_here(side);
        let session = self.features.diff.session.as_ref().ok_or(NOT_HERE)?;
        let found = session.found.as_ref().ok_or("Still comparing")?;
        let line = self.line_in(session, side).ok_or(NOT_HERE)?;
        // 違いの無い行からは、次のものが 1 つ目
        let next = found.hunks.partition_point(|h| lines_of(h, side).start <= line) as i64;
        let to = match here {
            Some(here) => here as i64 + steps,
            None if steps > 0 => next + steps - 1,
            None => next + steps,
        };
        if found.hunks.is_empty() {
            return Err("No differences".into());
        }
        let index = usize::try_from(to).ok().filter(|to| *to < found.hunks.len());
        let index = index.ok_or(if steps > 0 { "No more differences" } else { "No previous differences" })?;
        self.go_to_difference(index);
        Ok(())
    }

    /// 左右とも、その違いへ動かす。
    pub(super) fn go_to_difference(&mut self, index: usize) {
        let Some(session) = &mut self.features.diff.session else { return };
        let Some(hunk) = session.found.as_ref().and_then(|f| f.hunks.get(index)).cloned() else { return };
        let (windows, buffers) = (session.windows, session.buffers);
        let focus = windows.iter().position(|w| *w == self.windows.focus()).unwrap_or(1);
        let mut at = [0; 2];
        for (side, (window, id)) in windows.into_iter().zip(buffers).enumerate() {
            let text = self.buffers[id].text();
            let line = lines_of(&hunk, side).start.min(text.line_count() - 1);
            at[side] = line;
            if let Some(view) = self.windows.view_of(window, id) {
                view.cursor = text.line_start(line);
                (view.goal, view.selecting) = (None, None);
            }
        }
        session.found.iter_mut().for_each(|found| found.chosen = Some((index, at)));
        (session.tops, session.cursors) = (None, Some(at));
        self.display.shown_lines = Some((windows[focus], lines_of(&hunk, focus)));
    }

    /// 送った側に、もう片側を合わせる。空けた段があるので、左右の段の番号は同じになる。
    ///
    /// 比べ直しを待つ間は、空けた段が前の本文のものなので、上端だけを合わせる。カーソルは、返事が来てから合わせる。
    pub(crate) fn align_sides(&mut self, host: &mut dyn Host) {
        let Some(session) = self.features.diff.session.as_ref().filter(|s| s.found.is_some()) else { return };
        let windows = session.windows;
        let Some((tops, cursors)) = self.places(windows) else { return };
        let focus = windows.iter().position(|w| *w == self.windows.focus()).unwrap_or(1);
        let seqs = session.buffers.map(|id| self.buffers[id].log().seq());
        let is_current = session.found.as_ref().is_some_and(|found| found.seqs == seqs);
        let moves_cursor =
            |side: usize| is_current && session.cursors.is_none_or(|last| last[side] != cursors[side]);
        let moved =
            |side: &usize| moves_cursor(*side) || session.tops.is_none_or(|last| last[*side] != tops[*side]);
        let Some(leader) = [focus, 1 - focus].into_iter().find(moved) else { return };
        let moves_cursor = moves_cursor(leader);
        let place = |rows: &Rows<'_>, view: &mut View| {
            (rows.position(&view.top), rows.index_of(view.cursor), view.scroll_x)
        };
        let Some((top, cursor, scroll_x)) = self.with_rows(windows[leader], host, place) else { return };
        self.with_rows(windows[1 - leader], host, |rows, view| {
            // 高さの違うペインでは、終わりより先まで送ることになっても、そろえる方を取る
            view.top = rows.at_position(top);
            if moves_cursor {
                view.cursor = rows.line_start_at(cursor);
                (view.goal, view.selecting) = (None, None);
            }
            view.scroll_x = scroll_x;
        });
        let (tops, cursors) = self.places(windows).unzip();
        if let Some(session) = &mut self.features.diff.session {
            session.tops = tops;
            if is_current {
                session.cursors = cursors;
            }
        }
    }

    /// 左右の上端と、カーソルのある行。同じ行の中で動いただけなら、もう片側は動かさない。
    fn places(&self, windows: [WindowId; 2]) -> Option<([Top; 2], [usize; 2])> {
        let [a, b] = windows.map(|w| self.windows.view(w));
        let (a, b) = a.zip(b)?;
        let line = |view: &View| self.buffers[view.buffer].text().line_of(view.cursor);
        Some(([(a.top, a.scroll_x), (b.top, b.scroll_x)], [line(a), line(b)]))
    }
}

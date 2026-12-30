//! 2 つのフォルダを比べた一覧。

use std::path::PathBuf;

use style::Face;

use super::{Asked, Diff, FOLDERS_LAYER, NOT_HERE, Origin};
use crate::command::{CommandResult, CommandSpec, Context};
use crate::commands::INTERNAL;
use crate::editor::Editor;
use crate::event::{FolderComparison, Likeness, Reply, Task};
use crate::model::buffer::BufferId;
use crate::model::listing::{Page, Target, Thing};
use crate::outside::files::Pane;
use crate::outside::jobs::Answer;
use crate::outside::paths;

const NAME: &str = "*Dir Diff*";
const ACTIONS: &[(&str, &str)] = &[
    ("dir-diff-open", "Compare"),
    ("dir-diff-toggle-same", "Same files"),
    ("dir-diff-recompute", "Again"),
    ("dir-diff-quit", "Quit"),
];

/// 一覧に出している比較。次の比較が終わるまで、前のもののまま使える。
#[derive(Debug)]
pub(super) struct Folders {
    sides: [PathBuf; 2],
    found: FolderComparison,
    hides_same: bool,
    list: BufferId,
}

/// 一覧の 1 つのファイル。
#[derive(Clone, Debug, PartialEq)]
struct Pair {
    name: String,
    likeness: Likeness,
}

impl Thing for Pair {
    fn choose(&self, c: &mut Context<'_>, _stay: bool) -> CommandResult {
        c.editor.compare_pair(self)
    }
}

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("dir-diff-next", "Move to the next file", INTERNAL, |c| run(c, "listing-next")),
    CommandSpec::new("dir-diff-previous", "Move to the previous file", INTERNAL, |c| {
        run(c, "listing-previous")
    }),
    CommandSpec::new("dir-diff-open", "Compare this file side by side", INTERNAL, |c| {
        run(c, "listing-visit")
    }),
    CommandSpec::new("dir-diff-toggle-same", "Show or hide files that are the same", INTERNAL, |c| {
        let folders = c.editor.features.diff.folders.as_mut().ok_or(NOT_HERE)?;
        folders.hides_same = !folders.hides_same;
        c.editor.list_folders();
        Ok(())
    }),
    CommandSpec::new("dir-diff-recompute", "Compare the two folders again", INTERNAL, |c| {
        let sides = c.editor.features.diff.folders.as_ref().ok_or(NOT_HERE)?.sides.clone();
        let from = c.editor.windows.target_view().buffer;
        c.editor.compare_folders(sides, from)
    }),
    CommandSpec::new("dir-diff-quit", "Close this list", INTERNAL, |c| {
        let list = c.editor.features.diff.folders.as_ref().ok_or(NOT_HERE)?.list;
        c.editor.remove_buffer(list);
        Ok(())
    }),
];

fn run(c: &mut Context<'_>, name: &str) -> CommandResult {
    let spec = c.editor.catalog.get(name).ok_or(NOT_HERE)?;
    (spec.run)(c)
}

impl Editor {
    /// `from` は、頼んだときに見ていたバッファ。
    pub(super) fn compare_folders(&mut self, sides: [PathBuf; 2], from: BufferId) -> CommandResult {
        if sides.iter().any(paths::is_network) {
            return Err("Network folders are not compared".into());
        }
        if let Some(asked) = self.features.diff.comparing.take() {
            self.cancel(asked.request);
        }
        // 同じ 2 つの比べ直しなら、一覧を閉じたときにやめる
        let last = self.features.diff.folders.as_ref().filter(|f| f.sides == sides);
        let [old, new] = sides.clone();
        let task = Task::CompareFolders { old, new };
        let request = self.start(task, last.map(|f| f.list), |e, answer, _| e.folders_compared(answer));
        self.features.diff.comparing = Some(Asked { request, sides, from });
        self.echo("Comparing folders…");
        Ok(())
    }

    fn folders_compared(&mut self, answer: Answer) {
        let Some(asked) = Asked::answered(&mut self.features.diff.comparing, &answer) else { return };
        let found = match answer.reply {
            Reply::Folders(Ok(found)) => found,
            Reply::Folders(Err(reason)) => return self.echo(reason),
            _ => return,
        };
        let told = summary(&found);
        let is_here = self.is_still_at(asked.from);
        let last = self.features.diff.folders.take();
        let hides_same = last.as_ref().is_some_and(|f| f.hides_same && f.sides == asked.sides);
        // 前の一覧があれば、カーソルのファイルを覚えたまま書き直す
        let list = match last {
            Some(last) => last.list,
            None => self.fill_listing(NAME, FOLDERS_LAYER, Page::default()),
        };
        self.features.diff.folders = Some(Folders { sides: asked.sides, found, hides_same, list });
        self.list_folders();
        if is_here && self.view().buffer != list {
            self.visit(list, Pane::Here, None);
        }
        self.echo(told);
    }

    /// 一覧を作り直す。カーソルは同じファイルに残す。
    fn list_folders(&mut self) {
        let Some(folders) = &self.features.diff.folders else { return };
        let mut page = Page::default();
        for (label, dir) in ["A", "B"].into_iter().zip(&folders.sides) {
            let line = format!("{label}  {}", paths::abbreviate(dir, &self.env));
            page.line(&line, [(0..line.len(), Face::Heading)], None);
        }
        page.line(&summary(&folders.found), [], None);
        page.line("", [], None);
        for (name, likeness) in &folders.found.files {
            if folders.hides_same && *likeness == Likeness::Same {
                continue;
            }
            let (mark, face) = shown(*likeness);
            let pair = Pair { name: name.clone(), likeness: *likeness };
            page.line(&format!("{mark}  {name}"), face.map(|f| (0..mark.len(), f)), Some(Target::own(pair)));
        }
        if page.next_index() == 0 {
            let note = if folders.found.files.is_empty() { "No files" } else { "Every file is the same" };
            page.line(note, [(0..note.len(), Face::Comment)], None);
        }
        let kept = self.buffers.get(folders.list).and_then(|b| {
            let line = b.text().line_of(self.windows.cursor_in(folders.list, b));
            Some(b.listing.as_ref()?.get(b.listing.as_ref()?.at_line(line)?)?.1.clone())
        });
        let id = self.fill_listing(NAME, FOLDERS_LAYER, page);
        if let Some(buffer) = self.buffers.get_mut(id) {
            buffer.actions = ACTIONS;
            let same = kept.and_then(|target| buffer.listing.as_ref()?.line_of(&target));
            let at = same.map_or(buffer.first_item(), |line| buffer.text().line_start(line));
            buffer.last_point = at;
            self.display.reveals.extend(self.windows.place_cursors(id, buffer, at));
        }
    }

    fn compare_pair(&mut self, pair: &Pair) -> CommandResult {
        let folders = self.features.diff.folders.as_ref().ok_or(NOT_HERE)?;
        let (sides, list) = (folders.sides.clone(), folders.list);
        let mut guests = Vec::new();
        let missing = match pair.likeness {
            Likeness::OnlyOld => Some(1),
            Likeness::OnlyNew => Some(0),
            Likeness::Unknown => return Err(format!("Cannot read {}", pair.name)),
            Likeness::Same | Likeness::Differs => None,
        };
        let mut open = |side: usize| {
            let path = sides[side].join(&pair.name);
            if missing == Some(side) {
                let id = self.add_copy(&format!("{} <none>", paths::name_of(&path)), &path, String::new());
                guests.push(id);
                return id;
            }
            self.side_of(&path, &mut guests)
        };
        let buffers = [open(0), open(1)];
        self.compare_sides(buffers, guests, Some(Origin::Folders(list, pair.name.clone())))
    }

    /// 一覧の次か前の、違うファイルを比べる。
    pub(super) fn step_pair(&mut self, list: BufferId, name: &str, direction: i64) -> CommandResult {
        let listing = self.buffers.get(list).and_then(|b| b.listing.as_ref()).ok_or("The list is closed")?;
        let pairs = (0..listing.len()).filter_map(|i| {
            let (line, target) = listing.get(i)?;
            Some((line, target.get::<Pair>()?))
        });
        let pairs: Vec<_> = pairs.collect();
        let here = pairs.iter().position(|(_, pair)| pair.name == name).ok_or("The list has changed")?;
        let differs =
            |(_, pair): &&(usize, &Pair)| !matches!(pair.likeness, Likeness::Same | Likeness::Unknown);
        let next = if direction > 0 {
            pairs[here + 1..].iter().find(differs)
        } else {
            pairs[..here].iter().rev().find(differs)
        };
        let end = if direction > 0 { "No more differing files" } else { "No previous differing files" };
        let (line, pair) = next.map(|(line, pair)| (*line, (*pair).clone())).ok_or(end)?;
        // 戻ったときに、そのファイルの行にいるようにする
        if let Some(buffer) = self.buffers.get_mut(list) {
            let at = buffer.text().line_start(line);
            buffer.last_point = at;
            self.features.diff.session.iter_mut().for_each(|s| s.before.place_cursor(list, at));
        }
        self.compare_pair(&pair)
    }
}

impl Diff {
    /// 消えたバッファについて覚えていたことを捨てる。
    pub(crate) fn forget(&mut self, id: BufferId) {
        self.folders.take_if(|f| f.list == id);
    }
}

fn shown(likeness: Likeness) -> (&'static str, Option<Face>) {
    match likeness {
        Likeness::Same => ("= ", None),
        Likeness::Differs => ("!=", Some(Face::Modified)),
        Likeness::OnlyOld => ("< ", Some(Face::Removed)),
        Likeness::OnlyNew => (" >", Some(Face::Added)),
        Likeness::Unknown => ("??", Some(Face::Comment)),
    }
}

fn summary(found: &FolderComparison) -> String {
    let count = |of: Likeness| found.files.iter().filter(|(_, likeness)| *likeness == of).count();
    let mut told = format!(
        "{} differ, {} only in A, {} only in B, {} the same",
        count(Likeness::Differs),
        count(Likeness::OnlyOld),
        count(Likeness::OnlyNew),
        count(Likeness::Same)
    );
    let unknown = count(Likeness::Unknown);
    if unknown > 0 {
        told += &format!(", {unknown} unreadable");
    }
    if found.is_cut {
        told += "; stopped at the limit";
    }
    told
}

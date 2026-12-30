//! Git サイドバーからの操作。書き込む操作は、使う人が保管庫を信頼してから行う。

use std::path::{Path, PathBuf};

use git::{Change, LineKind, Operation, Status, diff_lines};
use serde_json::json;
use settings::Setting;
use style::Face;

use crate::command::{ArgSpec, Ask, CommandResult, CommandSpec, Context, Source};
use crate::commands::panels::git_panel::GIT;
use crate::commands::{INTERNAL, prompt};
use crate::editor::Editor;
use crate::event::{Reply, Request, Task};
use crate::input::keymap::Layer;
use crate::model::buffer::{Buffer, BufferId};
use crate::model::listing::{GitItem, Page, Target};
use crate::outside::files::{Pane, Spot};
use crate::outside::jobs::Answer;
use crate::outside::paths;

pub(in crate::commands) const MESSAGE_LAYER: Layer = Layer("git-commit");
pub(in crate::commands) const DIFF_LAYER: Layer = Layer("git-diff");
pub(super) const TRUST_COMMAND: &str = "git-trust";
const DISCARD: &str = "git-discard";
const MESSAGE: &str = "*Git Commit*";
/// 説明を書き終えるコマンドと、その名前。
const FINISH: &[(&str, &str)] = &[
    ("git-commit-finish", "Commit"),
    ("git-commit-and-push", "Commit & push"),
    ("git-commit-cancel", "Cancel"),
];
const DIFF: &str = "*Git Diff*";
/// 差分の上で使うコマンドと、その名前。
const READ: &[(&str, &str)] = &[
    ("diff-next-hunk", "Next"),
    ("diff-previous-hunk", "Previous"),
    ("listing-visit", "Visit"),
    ("quit-window", "Quit"),
];

/// 走っている、保管庫を変える操作。
#[derive(Debug)]
pub(crate) struct Running {
    /// `Pushing` のような、している間の言葉。
    pub label: &'static str,
    /// 済んだときに伝える文。
    done: String,
    next: Next,
}

/// 済んだら続けて行うこと。失敗したら行わない。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Next {
    Nothing,
    /// 記録から外したファイルを、ごみ箱に入れる。
    Trash(PathBuf),
    /// 書き終えた説明を閉じる。
    CloseMessage {
        and_push: bool,
    },
}

/// 待っている差分。
#[derive(Debug)]
pub(crate) struct Asked {
    request: Request,
    /// 見出しと、行の飛び先になるファイル。
    title: String,
    root: PathBuf,
    file: Option<PathBuf>,
    pane: Pane,
}

/// 信頼するか。もう信頼しているか、信頼の要らない操作なら尋ねない。
const TRUST: ArgSpec = prompt::yes_or_no(|ask| {
    let root = ask.editor.repository().map(|(root, _)| paths::abbreviate(root, &ask.editor.env));
    format!("Trust {}? Git will run its hooks and configured programs (y or n) ", root.unwrap_or_default())
})
.needed(needs_trust);

fn needs_trust(ask: &Ask<'_>) -> bool {
    let is_untracked =
        ask.command.name == DISCARD && matches!(change_here(ask.editor), Some((_, Change::Untracked, _)));
    !is_untracked && ask.editor.repository().is_some_and(|(root, _)| !ask.editor.trusts(root))
}

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new(TRUST_COMMAND, "Let Git run the programs this repository names", INTERNAL, |c| {
        trusted(c).map(|_| ())
    })
    .requires(in_repository)
    .args(&[TRUST]),
    CommandSpec::new("git-reload", "Read the repository again", INTERNAL, |c| {
        c.editor.doubt_history();
        Ok(())
    }),
    CommandSpec::new("git-commit", "Write a message and commit every change", INTERNAL, |c| {
        let root = trusted(c)?;
        let (count, branch) = c
            .editor
            .repository()
            .and_then(|(_, status)| status)
            .map_or_else(|| (0, None), |status| (status.entries.len(), status.branch.clone()));
        c.editor.write_message(root);
        let files = if count == 1 { "1 file".to_owned() } else { format!("{count} files") };
        let place = branch.map(|b| format!(" on {b}")).unwrap_or_default();
        c.echo(format!("Commit {files}{place}: type a message"));
        Ok(())
    })
    .requires(|e| {
        let is_clean = idle(e)?.1.entries.is_empty();
        if is_clean { Err("Nothing to commit".into()) } else { Ok(()) }
    })
    .args(&[TRUST]),
    CommandSpec::new("git-commit-finish", "Commit with this message", INTERNAL, |c| commit(c, false)),
    CommandSpec::new("git-commit-and-push", "Commit with this message, then push", INTERNAL, |c| {
        commit(c, true)
    }),
    CommandSpec::new("git-commit-cancel", "Throw this message away", INTERNAL, |c| {
        c.editor.close_message();
        c.echo("Commit canceled");
        Ok(())
    }),
    CommandSpec::new("git-push", "Push this branch", INTERNAL, |c| {
        trusted(c)?;
        c.editor.push_branch()
    })
    .requires(|e| if idle(e)?.1.branch.is_none() { Err(NO_BRANCH.into()) } else { Ok(()) })
    .args(&[TRUST]),
    CommandSpec::new("git-pull", "Pull into this branch", INTERNAL, |c| {
        let root = trusted(c)?;
        c.editor.write_git(&root, Operation::Pull, "Pulling", "Pulled", Next::Nothing);
        Ok(())
    })
    .requires(|e| {
        if idle(e)?.1.upstream.is_none() {
            Err("This branch does not follow a remote branch".into())
        } else {
            Ok(())
        }
    })
    .args(&[TRUST]),
    CommandSpec::new(DISCARD, "Discard the changes of this file", INTERNAL, discard)
        .requires(|e| {
            idle(e)?;
            change_here(e).map(|_| ()).ok_or("No changed file on this line".into())
        })
        .args(&[
            TRUST,
            prompt::yes_or_no(|ask| match change_here(ask.editor) {
                Some((path, change, _)) if change.is_new() => format!("Move {path} to the trash? (y or n) "),
                Some((path, ..)) => format!("Discard the changes of {path}? (y or n) "),
                None => String::new(),
            })
            .needed(|ask| ask.args.first().is_none_or(|a| a != "n")),
        ]),
    CommandSpec::new("git-tag", "Tag the last commit", INTERNAL, |c| {
        let root = trusted(c)?;
        let name = c.arg(1).to_owned();
        let done = format!("Tagged {name}");
        c.editor.write_git(&root, Operation::Tag { name }, "Tagging", done, Next::Nothing);
        Ok(())
    })
    .requires(|e| idle(e).map(|_| ()))
    .args(&[
        TRUST,
        ArgSpec::new(Source::Text(""), |_| "Tag the last commit as: ".into())
            .needed(|ask| ask.args.first().is_none_or(|a| a != "n"))
            .check(|_, typed| {
                let name = typed.trim();
                if name.is_empty() { Err("Type a name".into()) } else { Ok(name.into()) }
            }),
    ]),
    CommandSpec::new("git-push-tags", "Push every tag", INTERNAL, |c| {
        let root = trusted(c)?;
        c.editor.write_git(&root, Operation::PushTags, "Pushing tags", "Pushed the tags", Next::Nothing);
        Ok(())
    })
    .requires(|e| idle(e).map(|_| ()))
    .args(&[TRUST]),
    CommandSpec::new("diff-next-hunk", "Move to the next change", INTERNAL, |c| step_hunk(c, 1)),
    CommandSpec::new("diff-previous-hunk", "Move to the previous change", INTERNAL, |c| step_hunk(c, -1)),
];

const NO_BRANCH: &str = "Not on a branch";

fn in_repository(e: &Editor) -> CommandResult {
    e.repository().map(|_| ()).ok_or("Not in a Git repository".into())
}

/// 保管庫の様子が分かっていて、ほかの操作も走っていない。
fn idle(e: &Editor) -> Result<(&Path, &Status), String> {
    in_repository(e)?;
    if let Some(running) = &e.features.git.running {
        return Err(format!("{}…", running.label));
    }
    let known = e.repository().and_then(|(root, status)| Some((root, status?)));
    known.ok_or("Cannot read this repository".into())
}

/// 選んでいる、まだ記録していない変更。パスと種類と、変える前の名前。
fn change_here(e: &Editor) -> Option<(&str, Change, Option<&String>)> {
    match &e.item_here()?.target {
        Target::Git { item: GitItem::File { commit: None, path, change, from }, .. } => {
            Some((path, *change, from.as_ref()))
        }
        _ => None,
    }
}

/// 信頼している保管庫。尋ねて `y` なら、これからも信頼する。
fn trusted(c: &mut Context<'_>) -> Result<PathBuf, String> {
    let root = c.editor.repository().map(|(root, _)| root.to_owned()).ok_or("Not in a Git repository")?;
    if c.editor.trusts(&root) {
        return Ok(root);
    }
    if c.arg(0) != "y" {
        return Err("Not trusted: nothing was done".into());
    }
    let setting = Setting::find("gitTrustedRepositories").ok_or("No such setting")?;
    let known = c.editor.settings().trusted_repositories.iter().chain([&root]);
    let known = json!(known.collect::<Vec<_>>());
    c.editor.change_setting(setting, known);
    c.editor.doubt_history();
    Ok(root)
}

fn discard(c: &mut Context<'_>) -> CommandResult {
    let (path, change, from) = change_here(c.editor).ok_or("No changed file on this line")?;
    let (path, from) = (path.to_owned(), from.cloned());
    let root = c.editor.repository().map(|(root, _)| root.to_owned()).unwrap_or_default();
    let file = root.join(&path);
    if change != Change::Untracked {
        trusted(c)?;
    }
    if c.arg(1) != "y" {
        return Ok(());
    }
    let done = format!("Discarded the changes of {path}");
    match change {
        Change::Untracked => c.editor.trash_new_file(file),
        Change::Added | Change::Renamed => {
            c.editor.write_git(
                &root,
                Operation::Forget { path, from },
                "Discarding",
                done,
                Next::Trash(file),
            );
        }
        Change::Modified | Change::Deleted | Change::Conflicted => {
            c.editor.write_git(&root, Operation::Restore { path }, "Discarding", done, Next::Nothing);
        }
    }
    Ok(())
}

fn commit(c: &mut Context<'_>, and_push: bool) -> CommandResult {
    let (id, root) = c.editor.features.git.message.clone().ok_or("No message to commit with")?;
    let message = c.editor.buffers[id].text().to_string();
    if message.trim().is_empty() {
        return Err("Type a message first".into());
    }
    if let Some(running) = &c.editor.features.git.running {
        return Err(format!("{}…", running.label));
    }
    let next = Next::CloseMessage { and_push };
    c.editor.write_git(&root, Operation::Commit { message }, "Committing", "Committed", next);
    Ok(())
}

/// `@@` の行へ動く。
fn step_hunk(c: &mut Context<'_>, direction: i64) -> CommandResult {
    let text = c.editor.buffer().text();
    let here = text.line_of(c.editor.view().cursor);
    let is_hunk = |line: &usize| {
        let range = text.line_range(*line);
        text.slice(range.start..range.end.min(range.start + 2)) == "@@"
    };
    let found = if direction > 0 {
        (here + 1..text.line_count()).find(is_hunk)
    } else {
        (0..here).rev().find(is_hunk)
    };
    let at = text.line_start(found.ok_or("No more changes")?);
    c.doc().set_cursor(at);
    Ok(())
}

/// Git サイドバーの項目を使う。`stay` なら、サイドバーに残る。
pub(in crate::commands) fn choose(
    c: &mut Context<'_>,
    root: &Path,
    item: GitItem,
    stay: bool,
) -> CommandResult {
    match item {
        GitItem::Repository => Err("Nothing to show".into()),
        GitItem::Changes | GitItem::History | GitItem::Commit(_) => {
            c.editor.toggle_fold();
            Ok(())
        }
        GitItem::File { commit, path, change, .. } => {
            if !stay {
                c.editor.leave_panel(true);
            }
            let of = commit
                .as_ref()
                .map(|c| format!("  {}", c.get(..constants::git::SHORT_ID_CHARS).unwrap_or(c)));
            let title = format!("{path}{}", of.unwrap_or_default());
            let file = commit.is_none().then(|| root.join(&path));
            let operation = Operation::Diff { commit, path, is_new: change.is_new() };
            let request = c.editor.start_git(root, operation, |e, answer, _| e.show_diff(answer));
            let pane = if stay { Pane::Peek } else { Pane::Here };
            c.editor.features.git.diff = Some(Asked { request, title, root: root.to_owned(), file, pane });
            Ok(())
        }
    }
}

impl Editor {
    fn show_diff(&mut self, answer: Answer) {
        // 待つ間に別の行を選んだのなら、もう要らない
        let Some(asked) = self.features.git.diff.take_if(|a| a.request == answer.request) else { return };
        let is_in_panel = self.windows.focused_dock().is_some();
        if is_in_panel != (asked.pane == Pane::Peek) || self.mode.prompt().is_some() {
            return;
        }
        let output = match answer.reply {
            Reply::Git(Ok(output)) => output,
            Reply::Git(Err(reason)) => return self.echo(reason),
            _ => return,
        };
        let mut page = Page::default();
        page.line(&asked.title, [(0..asked.title.len(), Face::Heading)], None);
        for line in diff_lines(&output) {
            let face = match line.kind {
                LineKind::Added => Some(Face::Added),
                LineKind::Removed => Some(Face::Removed),
                LineKind::Place | LineKind::Note => Some(Face::Comment),
                LineKind::Context => None,
            };
            let place = asked.file.as_ref().zip(line.line);
            let target = place
                .map(|(path, line)| Target::File { path: path.clone(), spot: Some(Spot::Line(line, 0..0)) });
            page.line(line.text, face.map(|face| (0..line.text.len(), face)), target);
        }
        let id = self.fill_listing(DIFF, DIFF_LAYER, page);
        if let Some(buffer) = self.buffers.get_mut(id) {
            (buffer.folder, buffer.actions) = (Some(asked.root), READ);
        }
        self.visit(id, asked.pane, None);
    }

    /// 保管庫を変える操作を始める。
    fn write_git(
        &mut self,
        root: &Path,
        operation: Operation,
        label: &'static str,
        done: impl Into<String>,
        next: Next,
    ) {
        self.start_git(root, operation, |e, answer, _| e.git_written(answer.reply));
        self.features.git.running = Some(Running { label, done: done.into(), next });
        self.features.git.version += 1;
        self.echo(format!("{label}…"));
    }

    fn git_written(&mut self, reply: Reply) {
        let Some(running) = self.features.git.running.take() else { return };
        self.features.git.version += 1;
        // 失敗しても、途中までは変わっているかもしれない
        self.touched();
        self.doubt_history();
        match reply {
            Reply::Git(Ok(_)) => {
                self.echo(running.done);
                match running.next {
                    Next::Nothing => {}
                    Next::Trash(path) => self.trash_new_file(path),
                    Next::CloseMessage { and_push } => {
                        self.close_message();
                        if and_push && let Err(reason) = self.push_branch() {
                            self.echo(format!("Committed, but not pushed: {reason}"));
                        }
                    }
                }
            }
            Reply::Git(Err(reason)) => self.echo(reason),
            _ => {}
        }
    }

    fn push_branch(&mut self) -> CommandResult {
        let (root, status) = self.repository().ok_or("Not in a Git repository")?;
        let status = status.ok_or("Cannot read this repository")?;
        let branch = status.branch.clone().ok_or(NO_BRANCH)?;
        let publish = status.upstream.is_none().then_some(branch);
        let root = root.to_owned();
        self.write_git(&root, Operation::Push { publish }, "Pushing", "Pushed", Next::Nothing);
        Ok(())
    }

    fn trash_new_file(&mut self, path: PathBuf) {
        self.start(Task::Trash(path), None, |e, answer, _| {
            match answer.reply {
                Reply::Done(Ok(path)) => {
                    e.mark_thrown_away(&path);
                    e.echo(format!("Moved {} to the trash", path.display()));
                }
                Reply::Done(Err(reason)) => e.echo(reason),
                _ => {}
            }
            e.touched();
        });
    }

    /// 説明を書くバッファを出す。書きかけがあれば、その続き。何を記録するか見えるよう、サイドバーは残す。
    fn write_message(&mut self, root: PathBuf) {
        self.rest_panel();
        let old = self.features.git.message.take().filter(|(_, r)| *r == root).map(|(id, _)| id);
        let id = old.unwrap_or_else(|| {
            let name = self.buffers.unique_name(MESSAGE, None);
            self.buffers.add(Buffer::note(name, MESSAGE_LAYER, FINISH, root.clone(), self.env.line_ending))
        });
        self.features.git.message = Some((id, root));
        self.visit(id, Pane::Here, None);
    }

    fn close_message(&mut self) {
        if let Some((id, _)) = self.features.git.message.take() {
            let was_writing = self.windows.focused_view().buffer == id;
            self.remove_buffer(id);
            // 続けて送れるよう、書き始めた所へ戻る
            if was_writing && self.features.panels.is_shown(&GIT) {
                self.open_panel(&GIT);
            }
        }
    }
}

impl super::git_panel::Git {
    /// 消えたバッファについて覚えていたことを捨てる。
    pub(in crate::commands) fn forget(&mut self, id: BufferId) {
        self.message.take_if(|(message, _)| *message == id);
    }
}

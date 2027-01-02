//! Git サイドバーからの操作。書き込む操作は、使う人が保管庫を信頼してから行う。

use std::path::{Path, PathBuf};
use std::rc::Rc;

use git::{Change, LineKind, Operation, Status, diff_lines};
use serde_json::json;
use settings::Setting;
use style::Face;

use crate::command::{ArgSpec, Ask, CommandResult, CommandSpec, Context, Source, counted};
use crate::commands::diff::ChangedFile;
use crate::commands::panels::git::{GIT, GitItem, GitRow};
use crate::commands::{INTERNAL, NONE, prompt};
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{Effect, Reply, Request};
use crate::model::buffer::{Buffer, BufferId};
use crate::model::layer::Layer;
use crate::model::listing::Spot;
use crate::model::listing::{Page, Target, Thing};
use crate::model::marks::found::FoundLine;
use crate::model::revision::Basis;
use crate::outside::files::Pane;
use crate::outside::jobs::Answer;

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
    pub(super) request: Request,
    root: PathBuf,
    /// `Pushing` のような、している間の言葉。
    pub label: &'static str,
    /// 済んだときに伝える文。
    done: String,
    next: Next,
    /// `git-stop` で止めた。
    is_stopped: bool,
}

/// 済んだら続けて行うこと。失敗したら行わない。
#[derive(Clone, Debug)]
enum Next {
    Nothing,
    /// 記録から外したファイルを、ごみ箱に入れる。
    Trash(PathBuf),
    /// 書き終えた説明を閉じ、頼まれていれば送る。何を送るかは、頼んだ時に決めてある。
    Committed {
        message: BufferId,
        /// 記録した説明の本文。
        sent: Basis,
        push: Option<Operation>,
    },
}

/// 待っている差分。
#[derive(Debug)]
pub(crate) struct Asked {
    request: Request,
    /// 頼んだサイドバー。
    from: BufferId,
    /// 見出しと、行の飛び先になるファイル。
    title: String,
    root: PathBuf,
    file: Option<PathBuf>,
    stay: bool,
}

/// 信頼するか。もう信頼しているか、信頼の要らない操作なら尋ねない。
const TRUST: ArgSpec = prompt::yes_or_no(|ask| {
    let root = root_of(ask.subject).map(|root| paths::abbreviate(root, &ask.editor.env));
    format!("Trust {}? Git will run its hooks and configured programs (y or n) ", root.unwrap_or_default())
})
.needed(needs_trust);

/// 頼んだときに出ていた保管庫。尋ねている間に、別のものに替わることがある。
#[derive(Debug, PartialEq)]
struct Meant(PathBuf);

impl Thing for Meant {}

fn meant(e: &Editor) -> Option<Target> {
    e.repository().map(|(root, _)| Target::own(Meant(root.to_owned())))
}

fn root_of(subject: Option<&Target>) -> Option<&Path> {
    let subject = subject?;
    let meant = subject.get::<Meant>().map(|meant| &*meant.0);
    meant.or_else(|| subject.get::<GitRow>().map(|row| &*row.root))
}

/// 頼んだときの保管庫にある、保存していないファイル。
fn modified_there(ask: &Ask<'_>) -> Vec<BufferId> {
    root_of(ask.subject).map(|root| ask.editor.modified_below(root)).unwrap_or_default()
}

fn needs_trust(ask: &Ask<'_>) -> bool {
    let is_untracked =
        ask.command.name == DISCARD && matches!(change_of(ask.subject), Some((_, _, Change::Untracked, _)));
    !is_untracked && root_of(ask.subject).is_some_and(|root| !ask.editor.trusts(root))
}

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new(TRUST_COMMAND, "Let Git run the programs this repository names", INTERNAL, |c| {
        trusted(c).map(|_| ())
    })
    .requires(in_repository)
    .subject(meant)
    .args(&[TRUST]),
    CommandSpec::new("git-reload", "Read the repository again", INTERNAL, |c| {
        c.editor.doubt_history();
        Ok(())
    }),
    CommandSpec::new("git-commit", "Write a message and commit every change", INTERNAL, |c| {
        let root = trusted(c)?;
        if c.arg(1) == "y" {
            let modified = c.editor.modified_below(&root);
            c.editor.save_buffers(&modified)?;
        }
        let (count, branch) = c
            .editor
            .repository()
            .and_then(|(_, status)| status)
            .map_or_else(|| (0, None), |status| (status.entries.len(), status.branch.clone()));
        c.editor.write_message(root);
        let files = counted(count, "file");
        let place = branch.map(|b| format!(" on {b}")).unwrap_or_default();
        c.echo(format!("Commit {files}{place}: type a message"));
        Ok(())
    })
    .requires(|e| {
        let is_clean = idle(e)?.1.entries.is_empty();
        if is_clean { Err("Nothing to commit".into()) } else { Ok(()) }
    })
    .subject(meant)
    .args(&[
        TRUST,
        prompt::yes_or_no(|ask| {
            let names = ask.editor.names(&modified_there(ask));
            format!("Save {names} first, so that the commit has the changes? (y or n) ")
        })
        .needed(|ask| {
            let is_refused = ask.args.first().is_some_and(|a| a == "n");
            !is_refused && !modified_there(ask).is_empty()
        }),
    ]),
    CommandSpec::new("git-commit-finish", "Commit with this message", INTERNAL, |c| commit(c, false)),
    CommandSpec::new("git-commit-and-push", "Commit with this message, then push", INTERNAL, |c| {
        commit(c, true)
    }),
    CommandSpec::new("git-commit-cancel", "Throw this message away", INTERNAL, |c| {
        let (id, _) = message_here(c.editor)?;
        c.editor.close_message(id);
        c.echo("Commit canceled");
        Ok(())
    }),
    CommandSpec::new("git-push", "Push this branch", INTERNAL, |c| {
        let root = trusted(c)?;
        let push = push_of(c.editor.status_of(&root))?;
        c.editor.write_git(&root, push, "Pushing", "Pushed", Next::Nothing);
        Ok(())
    })
    .requires(|e| if idle(e)?.1.branch.is_none() { Err(NO_BRANCH.into()) } else { Ok(()) })
    .subject(meant)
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
    .subject(meant)
    .args(&[TRUST]),
    CommandSpec::new(DISCARD, "Discard the changes of this file", INTERNAL, discard)
        .requires(|e| {
            idle(e)?;
            change_of(e.subject().as_ref()).map(|_| ()).ok_or(NO_CHANGE.into())
        })
        .args(&[
            TRUST,
            prompt::yes_or_no(|ask| match change_of(ask.subject) {
                Some((_, path, change, _)) if change.is_new() => {
                    format!("Move {path} to the trash? (y or n) ")
                }
                Some((.., Change::Deleted, Some(from))) => format!("Put {from} back? (y or n) "),
                Some((_, path, _, Some(from))) => {
                    format!("Put {from} back and move {path} to the trash? (y or n) ")
                }
                Some((_, path, ..)) => format!("Discard the changes of {path}? (y or n) "),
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
    .subject(meant)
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
    .subject(meant)
    .args(&[TRUST]),
    CommandSpec::new("git-stop", "Stop the Git command that is running", NONE, |c| {
        let running = c.editor.features.git.running.as_mut().ok_or("Git is not running")?;
        running.is_stopped = true;
        // 途中まで済んでいるかもしれないので、終わりの知らせは受け取る
        c.editor.effects.push(Effect::Cancel(running.request));
        Ok(())
    }),
    CommandSpec::new("diff-next-hunk", "Move to the next change", INTERNAL, |c| step_hunk(c, 1)),
    CommandSpec::new("diff-previous-hunk", "Move to the previous change", INTERNAL, |c| step_hunk(c, -1)),
];

const NO_REPOSITORY: &str = "Not in a Git repository";
const NO_BRANCH: &str = "Not on a branch";
const NO_CHANGE: &str = "No changed file on this line";

fn in_repository(e: &Editor) -> CommandResult {
    e.repository().map(|_| ()).ok_or(NO_REPOSITORY.into())
}

/// 保管庫の様子が分かっていて、ほかの操作も走っていない。
fn idle(e: &Editor) -> Result<(&Path, &Status), String> {
    in_repository(e)?;
    if let Some(running) = &e.features.git.running {
        return Err(format!("{}…", running.label));
    }
    let (root, status) = e.repository().ok_or(NO_REPOSITORY)?;
    Ok((root, status.ok_or_else(|| e.why_unread(root))?))
}

/// まだ記録していない変更の行なら、その行と、パスと種類と、変える前の名前。
fn change_of(subject: Option<&Target>) -> Option<(&GitRow, &str, Change, Option<&String>)> {
    let row = subject?.get::<GitRow>()?;
    match &row.item {
        GitItem::File { commit: None, path, change, from } => Some((row, path, *change, from.as_ref())),
        _ => None,
    }
}

/// 今いるバッファが書きかけの説明なら、それと、記録する保管庫。
fn message_here(e: &Editor) -> Result<(BufferId, PathBuf), String> {
    let (id, buffer) = (e.view().buffer, e.buffer());
    let root = buffer.folder.clone().filter(|_| buffer.layer == Some(MESSAGE_LAYER));
    root.map(|root| (id, root)).ok_or("Not in a commit message".into())
}

/// 今のブランチを送る操作。
fn push_of(status: Option<&Status>) -> Result<Operation, String> {
    let status = status.ok_or("Cannot read this repository")?;
    let branch = status.branch.clone().ok_or(NO_BRANCH)?;
    Ok(Operation::Push { publish: status.upstream.is_none().then_some(branch) })
}

/// 頼んだときに出ていた、信頼している保管庫。尋ねて `y` なら、これからも信頼する。もう別のものが出ていれば断る。
fn trusted(c: &mut Context<'_>) -> Result<PathBuf, String> {
    let shown = c.editor.repository().map(|(root, _)| root).ok_or("Not in a Git repository")?;
    let meant = root_of(c.subject.as_ref()).is_none_or(|meant| paths::same_file(meant, shown, &c.editor.env));
    let root = if meant { shown.to_owned() } else { return Err("Another repository is shown now".into()) };
    if c.editor.trusts(&root) {
        return Ok(root);
    }
    if c.arg(0) != "y" {
        return Err("Not trusted: nothing was done".into());
    }
    let setting = Setting::find("gitTrustedRepositories").ok_or("No such setting")?;
    c.editor.include_in_setting(setting, json!(root));
    c.editor.doubt_history();
    Ok(root)
}

fn discard(c: &mut Context<'_>) -> CommandResult {
    let subject = c.subject.clone();
    let (row, path, change, from) = change_of(subject.as_ref()).ok_or(NO_CHANGE)?;
    let (root, file) = (&row.root, row.full(path));
    if change != Change::Untracked {
        trusted(c)?;
    }
    if c.arg(1) != "y" {
        return Ok(());
    }
    let (path, from) = (path.to_owned(), from.cloned());
    let done = format!("Discarded the changes of {path}");
    match change {
        Change::Untracked => c.editor.trash_new_file(file),
        Change::Added | Change::Renamed => {
            let forget = Operation::Forget { path, from };
            c.editor.write_git(root, forget, "Discarding", done, Next::Trash(file));
        }
        Change::Deleted if from.is_some() => {
            let forget = Operation::Forget { path, from };
            c.editor.write_git(root, forget, "Discarding", done, Next::Nothing);
        }
        Change::Modified | Change::Deleted | Change::Conflicted => {
            c.editor.write_git(root, Operation::Restore { path }, "Discarding", done, Next::Nothing);
        }
    }
    Ok(())
}

fn commit(c: &mut Context<'_>, and_push: bool) -> CommandResult {
    let (id, root) = message_here(c.editor)?;
    let message = c.editor.buffer().text().to_string();
    if message.trim().is_empty() {
        return Err("Type a message first".into());
    }
    if let Some(running) = &c.editor.features.git.running {
        return Err(format!("{}…", running.label));
    }
    let push = if and_push { Some(push_of(c.editor.status_of(&root))?) } else { None };
    let next = Next::Committed { message: id, sent: c.editor.buffer().basis(), push };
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
pub(super) fn choose(c: &mut Context<'_>, row: &GitRow, stay: bool) -> CommandResult {
    match &row.item {
        GitItem::Repository => Err("Nothing to show".into()),
        GitItem::Changes | GitItem::History | GitItem::Commit(_) => {
            c.editor.toggle_fold();
            Ok(())
        }
        GitItem::File { commit, path, change, from } => {
            let (commit, path, from) = (commit.clone(), path.clone(), from.clone());
            let file = ChangedFile { root: row.root.clone(), commit, path, change: *change, from };
            if stay {
                c.editor.ask_unified(&file, true);
            } else {
                c.editor.compare_change(file);
            }
            Ok(())
        }
    }
}

impl Editor {
    /// 変わった行だけを続けて書いた差分を見せる。
    pub(in crate::commands) fn ask_unified(&mut self, file: &ChangedFile, stay: bool) {
        let ChangedFile { root, commit, path, change, .. } = file.clone();
        let of =
            commit.as_ref().map(|c| format!("  {}", c.get(..constants::git::SHORT_ID_CHARS).unwrap_or(c)));
        let title = format!("{path}{}", of.unwrap_or_default());
        let file = commit.is_none().then(|| paths::clean(&root.join(&path)));
        let operation = Operation::Diff { commit, path, is_new: change.is_new() };
        let request = self.start_git(&root, operation, |e, answer, _| e.show_diff(answer));
        self.waits_for_conversion(request);
        self.features.git.diff = Some(Asked { request, from: self.view().buffer, title, root, file, stay });
    }

    /// 届くまではサイドバーに残る。待つ間に打ったキーが、見ていたファイルに入らないようにする。
    fn show_diff(&mut self, answer: Answer) {
        // 待つ間に別の行を選んだのなら、もう要らない
        let Some(asked) = self.features.git.diff.take_if(|a| a.request == answer.request) else { return };
        if !self.may_take_screen(asked.from) {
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
            let text = line.text.get(1..).unwrap_or_default().trim_end_matches('\r');
            // 本文は、ファイルの頭の BOM を除いて読んである
            let text = text.strip_prefix('\u{FEFF}').filter(|_| line.line == Some(0)).unwrap_or(text);
            // 消えた行は今の本文に無い。読めない文字があると、同じ行でも違って見える
            let is_there =
                matches!(line.kind, LineKind::Added | LineKind::Context) && !text.contains('\u{FFFD}');
            let spot = |line| match is_there {
                true => Spot::Found(Rc::new(FoundLine { line, text: text.into(), is_cut: false }), 0..0),
                false => Spot::Line(line, 0..0),
            };
            let target =
                place.map(|(path, line)| Target::File { path: path.clone(), spot: Some(spot(line)) });
            page.line(line.text, face.map(|face| (0..line.text.len(), face)), target);
        }
        let id = self.fill_listing(DIFF, DIFF_LAYER, page);
        if let Some(buffer) = self.buffers.get_mut(id) {
            (buffer.folder, buffer.actions) = (Some(asked.root), READ);
        }
        if !asked.stay {
            self.leave_panel(true);
        }
        self.visit(id, if asked.stay { Pane::Peek } else { Pane::Here }, None);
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
        let request = self.start_git(root, operation, |e, answer, _| e.git_written(answer.reply));
        // 途中で止めると、保管庫が中途半端に残る
        self.hold_quit(request, "Waiting for Git to finish… (M-x git-stop to stop it)");
        let root = root.to_owned();
        self.features.git.running =
            Some(Running { request, root, label, done: done.into(), next, is_stopped: false });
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
                    Next::Committed { message, sent, push } => {
                        // 待つ間に打ち足した分は、記録に入っていない
                        if self.buffers.get(message).is_some_and(|b| b.is_at(&sent)) {
                            self.close_message(message);
                        }
                        if let Some(push) = push {
                            self.write_git(&running.root, push, "Pushing", "Pushed", Next::Nothing);
                        }
                    }
                }
            }
            Reply::Git(Err(reason)) => {
                // 終えるのを待っていたなら、やめる。終えてしまうと、できなかったことが伝わらない
                if !running.is_stopped {
                    self.files.cancel_quit();
                }
                self.echo(reason);
            }
            _ => {}
        }
    }

    fn trash_new_file(&mut self, path: PathBuf) {
        self.move_to_trash(path, |e, answer, _| {
            match answer.reply {
                Reply::Done(Ok(path)) => {
                    e.mark_thrown_away(&path);
                    e.echo(format!("Moved {} to the trash", path.display()));
                }
                Reply::Done(Err(reason)) => {
                    e.files.cancel_quit();
                    e.echo(reason);
                }
                _ => {}
            }
            e.touched();
        });
    }

    /// 説明を書くバッファを出す。書きかけがあれば、その続き。何を記録するか見えるよう、サイドバーは残す。
    fn write_message(&mut self, root: PathBuf) {
        self.rest_panel();
        let is_here = |folder: &PathBuf| paths::same_file(folder, &root, &self.env);
        let is_old = |b: &Buffer| b.layer == Some(MESSAGE_LAYER) && b.folder.as_ref().is_some_and(is_here);
        let id = self.buffers.find(is_old).unwrap_or_else(|| {
            let name = self.buffers.unique_name(MESSAGE, None);
            self.buffers.add(Buffer::note(name, MESSAGE_LAYER, FINISH, root.clone(), self.env.line_ending))
        });
        // 送る枝は、今見ている様子から決める。様子は、書き方ごとに覚えてある
        self.buffers.get_mut(id).into_iter().for_each(|b| b.folder = Some(root.clone()));
        self.visit(id, Pane::Here, None);
    }

    /// 説明のバッファを閉じる。書き出してふつうのファイルになっていたら、残す。
    fn close_message(&mut self, id: BufferId) {
        if self.buffers.get(id).is_none_or(|b| b.layer != Some(MESSAGE_LAYER)) {
            return;
        }
        let was_writing = self.windows.focused_view().buffer == id;
        self.remove_buffer(id);
        // 続けて送れるよう、書き始めた所へ戻る
        if was_writing && self.features.panels.is_shown(&GIT) {
            self.open_panel(&GIT);
        }
    }
}

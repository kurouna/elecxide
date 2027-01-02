//! 1 つのファイルを、最後のコミットと比べる。どの保管庫のものか、変わっているかは、頼まれてから調べる。
//!
//! 頼む側が渡すのは、ファイルの並びだけ。比べるものが無ければ、ふつうに開く。

use std::path::{Path, PathBuf};

use git::{Change, Operation, Status};

use super::ChangedFile;
use crate::command::CommandResult;
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::{FileState, Reply, Request, Task};
use crate::outside::jobs::Answer;
use crate::window::layout::WindowId;

/// 順に見ていくファイル。絶対パス。
#[derive(Clone, Debug)]
pub(super) struct Tour {
    files: Vec<PathBuf>,
    at: usize,
}

impl Tour {
    fn file(&self) -> &Path {
        &self.files[self.at]
    }
}

/// 比べるものがあるかを調べているファイル。
#[derive(Debug)]
pub(super) struct Seeking {
    request: Request,
    tour: Tour,
    /// 比べている所から、次か前へ動いている向き。選んだものなら `None`。
    step: Option<i64>,
    /// 調べている保管庫。
    root: PathBuf,
    /// 頼んだときに選んでいたペイン。
    from: WindowId,
    /// 比べずに、ふつうに開くわけ。
    why: String,
}

impl Seeking {
    pub fn request(&self) -> Request {
        self.request
    }
}

impl Editor {
    /// `files` の `at` 番目を、最後のコミットと比べる。比べるものが無ければ、ふつうに開く。
    ///
    /// 比べている所の「次のファイル」は、`files` の中を動く。頼んだサイドバーは、続けて選べるよう残す。
    pub(in crate::commands) fn compare_with_head(&mut self, files: Vec<PathBuf>, at: usize) -> CommandResult {
        let file = files.get(at).ok_or("No such file")?;
        if paths::is_network(file) {
            return Err(format!("Not opened: {}", file.display()));
        }
        // 道具の書いたパスは、区切りが混じっていることがある
        let files = files.iter().map(|file| paths::clean(file)).collect();
        self.seek_change(Tour { files, at }, None);
        Ok(())
    }

    /// 並びの中の、次か前のファイル。変わっていないものは飛ばす。
    pub(super) fn step_tour(&mut self, tour: Tour, direction: i64) -> CommandResult {
        let end = if direction > 0 { "No more changed files" } else { "No previous changed files" };
        let Tour { files, mut at } = tour;
        loop {
            at = at.checked_add_signed(direction as isize).filter(|at| *at < files.len()).ok_or(end)?;
            if !paths::is_network(&files[at]) {
                break;
            }
        }
        self.seek_change(Tour { files, at }, Some(direction));
        Ok(())
    }

    fn seek_change(&mut self, tour: Tour, step: Option<i64>) {
        self.drop_waiting();
        let dir = tour.file().parent().unwrap_or(tour.file()).to_owned();
        let request = self.start(Task::Project { dir }, None, |e, answer, _| {
            let Some(seeking) = e.sought(&answer) else { return };
            let Reply::Project(project) = answer.reply else { return };
            if project.git_dir.is_none() {
                return e.nothing_to_compare(seeking, "Not in a Git repository".into());
            }
            let request = e.start_git(&project.root, Operation::Status, |e, answer, _| {
                let Some(seeking) = e.sought(&answer) else { return };
                match answer.reply {
                    Reply::Git(Ok(output)) => e.compare_sought(seeking, &Status::parse(&output)),
                    Reply::Git(Err(reason)) if seeking.step.is_some() => e.echo(reason),
                    Reply::Git(Err(reason)) => e.nothing_to_compare(seeking, not_compared(&reason)),
                    _ => {}
                }
            });
            e.waits_for_conversion(request);
            e.features.diff.seeking = Some(Seeking { request, root: project.root, ..seeking });
        });
        self.waits_for_conversion(request);
        let from = self.windows.focus();
        self.features.diff.seeking =
            Some(Seeking { request, tour, step, root: PathBuf::new(), from, why: String::new() });
    }

    /// 比べる中身を読めなかった。
    pub(super) fn skip_change(&mut self, tour: Tour, step: Option<i64>, from: WindowId, reason: &str) {
        if step.is_some() {
            self.note_skipped(tour.file(), reason);
        }
        let seeking =
            Seeking { request: Request(0), tour, step, root: PathBuf::new(), from, why: String::new() };
        self.nothing_to_compare(seeking, not_compared(reason));
    }

    pub(super) fn note_skipped(&mut self, file: &Path, reason: &str) {
        self.features.diff.skipped.push(format!("Skipped {} ({reason})", paths::name_of(file)));
    }

    /// 飛ばしたものがあれば、それと一緒に伝える。
    pub(super) fn echo_skipped(&mut self, text: &str) {
        let skipped = std::mem::take(&mut self.features.diff.skipped);
        let all: Vec<_> = skipped.iter().map(String::as_str).chain([text]).collect();
        self.echo(all.join("; "));
    }

    /// まだ要る返事なら、それを待っていたもの。頼んだ所を離れていれば、画面を取り上げない。
    fn sought(&mut self, answer: &Answer) -> Option<Seeking> {
        let seeking = self.features.diff.seeking.take_if(|seeking| seeking.request == answer.request)?;
        self.stays_at(seeking.from).then_some(seeking)
    }

    fn compare_sought(&mut self, seeking: Seeking, status: &Status) {
        let same = "No changes since the last commit";
        let Seeking { tour, root, .. } = &seeking;
        let Some(inside) = paths::below(tour.file(), root, &self.env) else {
            return self.nothing_to_compare(seeking, same.into());
        };
        let is_it = |path: &str| paths::same_file(Path::new(path), &inside, &self.env);
        let all = || status.entries.iter().filter(|entry| is_it(&entry.path));
        // 記録から外しただけなら、消えたものと新しいものの 2 つが並ぶ
        let is_there = all().any(|entry| entry.change == Change::Untracked);
        let now = all().find(|entry| entry.change != Change::Untracked).or_else(|| all().next());
        // 後から名前を変えたものは、前の名前でも見つける
        let found = now.or_else(|| status.entries.iter().find(|e| e.from.as_deref().is_some_and(is_it)));
        let Some(entry) = found else { return self.nothing_to_compare(seeking, same.into()) };
        let is_kept = entry.change == Change::Deleted && is_there;
        let file = ChangedFile {
            root: root.clone(),
            commit: None,
            path: entry.path.clone(),
            change: if is_kept { Change::Modified } else { entry.change },
            from: entry.from.clone(),
        };
        self.compare_of(file, Some(seeking.tour), seeking.step);
    }

    /// 比べるものが無い。順に見ている途中なら次へ、選んだものなら、ふつうに開く。
    fn nothing_to_compare(&mut self, seeking: Seeking, why: String) {
        let Seeking { tour, step, from, .. } = seeking;
        if let Some(direction) = step {
            return self.step_tour(tour, direction).unwrap_or_else(|reason| self.echo_skipped(&reason));
        }
        let path = tour.file().to_owned();
        let request = self.start(Task::Stat(vec![path]), None, move |e, answer, _| {
            let Some(seeking) = e.sought(&answer) else { return };
            let Reply::States(states) = answer.reply else { return };
            let path = seeking.tour.file().to_owned();
            let is_open = e.buffer_visiting(&path).is_some();
            if !is_open && !matches!(states[..], [FileState::Present(_) | FileState::Folder]) {
                return e.echo(format!("No such file: {}", path.display()));
            }
            // 片側だけを替えると、比べる前の画面に戻れなくなる
            let _ = e.quit_diff();
            e.open_noting(path, seeking.why);
        });
        self.waits_for_conversion(request);
        self.features.diff.seeking = Some(Seeking { request, tour, step, root: PathBuf::new(), from, why });
    }
}

fn not_compared(reason: &str) -> String {
    format!("Not compared: {reason}")
}

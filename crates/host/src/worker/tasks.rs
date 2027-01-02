//! 裏の仕事の中身。

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ::agent::Connection;
use compare::Comparison;
use constants::APP_NAME;
use constants::migemo::IDLE;
use constants::preview::DIAGRAM_TIMEOUT;
use document::Tools;
use editor::{FileList, Reply, Revision, Task};

use crate::input_method::lookup::{self, Place};
use crate::process::{agent, control::Control, gather, live};
use crate::repository::{self, git_process};
use crate::worker::paper;
use crate::worker::preview::apart::Apart;
use crate::worker::preview::figures::Folder;
use crate::worker::preview::{self, Source};
use crate::{files, folders, lexicon, local, plugins, search, translation};

const FELL: &str = "Something went wrong inside the editor";

/// `work` の答え。途中で落ちたら、訳を `fell` に渡して作る。落ちた仕事のものは、もう誰も使わない。
pub fn answer_of<R>(work: impl FnOnce() -> R, fell: impl FnOnce(String) -> R) -> R {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| fell(FELL.into()))
}

/// `task` を行う `work` が途中で落ちても、最後の返事を 1 つ返す。頼んだ側が、来ない返事を待ち続けない。
pub fn to_the_end(task: &Task, send: impl Fn(Reply, bool), work: impl FnOnce(&dyn Fn(Reply, bool))) {
    let is_answered = Cell::new(false);
    let tell = |reply, done| {
        is_answered.set(done);
        send(reply, done);
    };
    let fell = |reason| (!is_answered.get()).then(|| task.broken(reason));
    let left = answer_of(
        || {
            work(&tell);
            None
        },
        fell,
    );
    left.into_iter().for_each(|reply| send(reply, true));
}

/// 文書に絵を入れる道具。`dir` は、画像を探し始めるフォルダ。
fn tools<'a>(
    program: Option<&'a Path>,
    dir: Option<&'a Path>,
    control: &'a Control,
) -> (Apart<'a>, Folder<'a>) {
    (Apart { program, control, limit: DIAGRAM_TIMEOUT }, Folder(dir))
}

/// `before` の仕事がどれも終わるのを、合わせて `patience` まで待つ。
///
/// 口は、待ち終えたら手放す。持ち続けると、終わったものが終わっていないように見え、次のものもまた待つ。
pub fn have_ended(before: Vec<Arc<Control>>, patience: Duration) -> Result<(), String> {
    let limit = Instant::now() + patience;
    let have_ended = before.iter().all(|control| control.wait(limit));
    have_ended.then_some(()).ok_or_else(|| "The one before this has not ended yet: try again".into())
}

/// 終わるまで動かす。`send` には、途中の返事と、最後に 1 つだけ `true` を付けた返事を渡す。
///
/// 始まる前に止められていても、最後の返事は返す。途中までの結果や、終わったことを待つ人がいる。
/// 何も動かさずに終わるのは、それぞれの仕事の役目。
pub fn run(task: &Task, program: Option<&Path>, control: &Control, send: impl Fn(Reply, bool)) {
    match task {
        Task::ListDir { dir, is_chosen } => {
            let is_far = !is_chosen && local::end_of(dir) == local::End::Elsewhere;
            send(if is_far { Reply::Withheld } else { Reply::Entries(files::list(dir)) }, true);
        }
        Task::Project { dir } => send(Reply::Project(repository::project(dir)), true),
        Task::Create { path, is_dir } => send(Reply::Done(files::create(path, *is_dir)), true),
        Task::Trash(path) => {
            let trashed = platform::trash(path).map(|()| path.clone());
            send(Reply::Done(trashed.map_err(|e| format!("Cannot trash {}: {e}", path.display()))), true);
        }
        Task::BrowseFile(path) => {
            let opened = platform::browse_file(path).map(|()| path.clone());
            send(Reply::Done(opened.map_err(|e| format!("Cannot open {}: {e}", path.display()))), true);
        }
        Task::Reveal(path) => {
            let shown = platform::reveal(path).map(|()| path.clone());
            send(Reply::Done(shown.map_err(|e| format!("Cannot show {}: {e}", path.display()))), true);
        }
        Task::Print(page) => {
            let (draw, fetch) = tools(program, page.dir.as_deref(), control);
            let shown =
                paper::print(page, &Tools { draw: &draw, fetch: &fetch }, platform::browse_file, control);
            send(Reply::Done(shown.map_err(|e| format!("Cannot print: {e}"))), true);
        }
        Task::ExportPdf { page, layout, path, guard } => {
            let (draw, fetch) = tools(program, page.dir.as_deref(), control);
            let tools = Tools { draw: &draw, fetch: &fetch };
            let browser = platform::pdf_browser();
            let written = paper::export(page, layout, (path, *guard), &tools, browser.as_deref(), control);
            send(Reply::Saved(written), true);
        }
        Task::Git { root, is_trusted, operation } => {
            send(Reply::Git(git_process::run(root, *is_trusted, operation, control)), true);
        }
        Task::Candidates { helper, profile, home } => {
            lookup::run(&Place { helper, profile, home }, IDLE, control, send);
        }
        Task::Lexicon { profile, order } => {
            send(Reply::Lexicon(lexicon::run(profile, order.clone()).map(Box::new)), true);
        }
        Task::Stat(paths) => send(Reply::States(paths.iter().map(|p| files::state(p)).collect()), true),
        Task::Load { path } => send(Reply::Loaded(files::load(path)), true),
        Task::Reload { path, basis } => {
            let read = files::load(path)
                .map(|file| file.map(|content| Revision::new(basis.clone(), content).into()));
            send(Reply::Reloaded(read), true);
        }
        Task::Compare { old, new, options } => {
            let found = Comparison::new(old, new, *options, &|| control.is_stopped());
            send(Reply::Compared(found.ok_or("stopped".into())), true);
        }
        Task::CompareFolders { old, new } => send(Reply::Folders(folders::compare(old, new, control)), true),
        // 新しいつなぎ方は、ここで、つなぎ役と通り道を選ぶ
        Task::Agent { connection: Connection::Acp { line }, dir, opening } => {
            let (at, version) = (dir.to_string_lossy(), env!("CARGO_PKG_VERSION"));
            let mut client = acp::Client::new(at, APP_NAME, version, opening.clone());
            agent::run(line, dir, &mut client, control, send);
        }
        Task::AgentPast { connection: Connection::Acp { line }, dir } => {
            let (at, version) = (dir.to_string_lossy(), env!("CARGO_PKG_VERSION"));
            agent::run(line, dir, &mut acp::Historian::new(at, APP_NAME, version), control, send);
        }
        Task::Translator => translation::run(control, send),
        Task::Typeset { manuscript, ink, dir, drawings } => {
            let source = Source { manuscript, ink, drawings };
            let (draw, fetch) = tools(program, dir.as_deref(), control);
            preview::show(&source, &Tools { draw: &draw, fetch: &fetch }, control, send);
        }
        Task::ListFiles { dir, is_whole_project } => {
            let root = if *is_whole_project { repository::root(dir) } else { dir.clone() };
            let list = |files, is_cut| Reply::Files(FileList { root: root.clone(), files, is_cut });
            let is_cut = search::list_files(&root, control, |files| send(list(files, false), false));
            send(list(Vec::new(), is_cut), true);
        }
        Task::Run(run) => send(Reply::Ran(gather::run(run, control)), true),
        Task::Shell { dir } => live::run(dir, program, control, send),
        Task::Plugin(order) => send(Reply::Plugin(plugins::run(order, control)), true),
        Task::Grep(query) => {
            let summary = search::grep(query, control, |files| send(Reply::Matches(files), false));
            send(Reply::Searched(summary), true);
        }
    }
}

//! ファイルを選ぶ OS の画面。

use std::fmt::Display;
use std::path::PathBuf;

use editor::{FileDialog, HostEvent, Input, Reply, Request};
use futures_channel::oneshot;
use gpui::{AppContext as _, Context, PathPromptOptions, Task, Window};

use crate::view::EditorView;

type Chosen = Result<Option<PathBuf>, String>;

/// 画面を出し、閉じたら編集器に答えを渡す。
pub(crate) fn show(
    request: Request,
    dialog: FileDialog,
    window: &mut Window,
    cx: &mut Context<'_, EditorView>,
) {
    let chosen = ask(dialog, window, cx);
    cx.spawn_in(window, async move |this, cx| {
        let reply = Reply::Chosen(chosen.await);
        let _ = this.update_in(cx, |view, window, cx| {
            let event = HostEvent::Reply { request, reply, done: true };
            let _ = view.input(Input::Host(event), window, cx);
        });
    })
    .detach();
}

fn ask(dialog: FileDialog, window: &Window, cx: &mut Context<'_, EditorView>) -> Task<Chosen> {
    match dialog {
        FileDialog::Open { dir } => {
            // gpui の画面には、始めるフォルダを渡せない
            if let Some(ask) = platform::file_picker(window, &dir) {
                let (sender, chosen) = oneshot::channel();
                // 閉じるまで戻らない。その間も、親のウィンドウは OS の知らせに応え続けなければならない
                std::thread::spawn(move || sender.send(ask()));
                return cx.background_spawn(async move { said(chosen.await) });
            }
            let options =
                PathPromptOptions { files: true, directories: false, multiple: false, prompt: None };
            let chosen = cx.prompt_for_paths(options);
            cx.background_spawn(async move {
                said(chosen.await).map(|paths| paths.and_then(|paths| paths.into_iter().next()))
            })
        }
        FileDialog::Save { dir, name } => {
            let name = Some(&*name).filter(|name| !name.is_empty());
            let chosen = cx.prompt_for_new_path(&dir, name);
            cx.background_spawn(async move { said(chosen.await) })
        }
    }
}

/// 画面が答えずに消えたのも、失敗として伝える。
fn said<T, E: Display>(answer: Result<Result<T, E>, oneshot::Canceled>) -> Result<T, String> {
    answer.map_err(|_| "it has stopped".to_owned())?.map_err(|e| e.to_string())
}

//! ファイルを選ぶ OS の画面。

use std::path::PathBuf;

use editor::{FileDialog, HostEvent, Input, Reply, Request};
use futures_channel::oneshot;
use gpui::{AppContext as _, Context, PathPromptOptions, Window};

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
        let reply = Reply::Chosen(chosen.await.unwrap_or_else(|_| Err("it has stopped".into())));
        let _ = this.update_in(cx, |view, window, cx| {
            let event = HostEvent::Reply { request, reply, done: true };
            let _ = view.input(Input::Host(event), window, cx);
        });
    })
    .detach();
}

fn ask(
    dialog: FileDialog,
    window: &Window,
    cx: &mut Context<'_, EditorView>,
) -> impl Future<Output = Result<Chosen, oneshot::Canceled>> + use<> {
    let plain = |e: &dyn std::fmt::Display| e.to_string();
    let (sender, receiver) = oneshot::channel();
    match dialog {
        FileDialog::Open { dir } => {
            // gpui の画面には、始めるフォルダを渡せない
            if let Some(ask) = platform::file_picker(window, &dir) {
                // 閉じるまで戻らない。その間も、親のウィンドウは OS の知らせに応え続けなければならない
                std::thread::spawn(move || sender.send(ask().map_err(|e| plain(&e))));
            } else {
                let options =
                    PathPromptOptions { files: true, directories: false, multiple: false, prompt: None };
                let paths = cx.prompt_for_paths(options);
                cx.background_spawn(async move {
                    let Ok(paths) = paths.await else { return };
                    let first = |paths: Option<Vec<PathBuf>>| paths?.into_iter().next();
                    let _ = sender.send(paths.map(first).map_err(|e| plain(&e)));
                })
                .detach();
            }
        }
        FileDialog::Save { dir, name } => {
            let path = cx.prompt_for_new_path(&dir, Some(&name).filter(|n| !n.is_empty()).map(|n| &**n));
            cx.background_spawn(async move {
                let Ok(path) = path.await else { return };
                let _ = sender.send(path.map_err(|e| plain(&e)));
            })
            .detach();
        }
    }
    receiver
}

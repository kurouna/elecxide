//! gpui での描画と入力。編集の規則は持たず、`host::Session` に渡して返ってきた `Frame` を描く。
//!
//! 画面の要らないもの (`layout`、`input::keys`、`speech`、`draw::measure`) は公開し、画面なしで試験する。

#![allow(elided_lifetimes_in_paths, reason = "gpui の Context<Self> は省略して書くのが慣例")]

pub mod draw;
pub mod input;
pub mod layout;
pub mod speech;
mod view;

use std::path::PathBuf;
use std::sync::Arc;

use constants::ui::{WINDOW_SIZE, WINDOW_TITLE};
use futures_channel::mpsc::unbounded;
use gpui::prelude::*;
use gpui::{App, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use host::clipboard::Clipboard;
use host::{Paths, Session};

use draw::measure::OsClipboard;
use view::EditorView;

/// ウィンドウを開き、閉じるまで戻らない。
pub fn run(paths: Paths, files: Vec<PathBuf>) {
    let (wake, woken) = unbounded();
    // ウィンドウを作っている間に、裏でファイルを読ませる
    let session = Session::start(&paths, files, Arc::new(move || _ = wake.unbounded_send(())));
    gpui_platform::application().run(move |cx: &mut App| {
        if let Some(clipboard) = Clipboard::of_os() {
            cx.set_global(OsClipboard(clipboard));
            // 手放すと、頼んだ分を書き終えるのを待つ
            cx.on_app_quit(|cx| {
                drop(cx.has_global::<OsClipboard>().then(|| cx.remove_global::<OsClipboard>()));
                std::future::ready(())
            })
            .detach();
        }
        let (width, height) = WINDOW_SIZE;
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(width), px(height)), cx)),
            titlebar: Some(TitlebarOptions { title: Some(WINDOW_TITLE.into()), ..Default::default() }),
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| cx.new(|cx| EditorView::new(session, woken, window, cx)))
            .detach_and_log_err(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}

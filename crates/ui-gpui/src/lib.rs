//! gpui での描画と入力。編集の規則は持たず、`host::Session` に渡して返ってきた `Frame` を描く。
//!
//! 画面の要らないもの (`layout`、`input::keys`、`speech`、`draw::measure`) は公開し、画面なしで試験する。

#![allow(elided_lifetimes_in_paths, reason = "gpui の Context<Self> は省略して書くのが慣例")]

mod dialog;
pub mod draw;
pub mod input;
pub mod layout;
mod place;
pub mod speech;
mod view;

use std::path::PathBuf;
use std::sync::Arc;

use constants::ui::WINDOW_TITLE;
use futures_channel::mpsc::unbounded;
use gpui::prelude::*;
use gpui::{App, TitlebarOptions, WindowOptions};
use host::{Paths, Session};

use draw::measure::{Board, Ours};
use view::EditorView;

/// ウィンドウを開き、閉じるまで戻らない。開けなければ、わけを知らせて、失敗として終わる。
pub fn run(paths: Paths, files: Vec<PathBuf>) {
    let (wake, woken) = unbounded();
    let config = paths.config.clone();
    // ウィンドウを作っている間に、裏でファイルを読ませる
    let session = Session::start(&paths, files, Arc::new(move || _ = wake.unbounded_send(())));
    gpui_platform::application().run(move |cx: &mut App| {
        draw::fonts::add_bundled(cx.text_system());
        cx.set_global(Board::of_os());
        // 手放すと、頼んだ分を書き終えるのを待つ
        cx.on_app_quit(|cx| {
            cx.set_global(Board::Here(Ours::default()));
            std::future::ready(())
        })
        .detach();
        let (display_id, window_bounds) = place::restored(session.placement(), cx);
        let options = WindowOptions {
            display_id,
            window_bounds,
            // Linux では、これで `.desktop` と結び付けて、アイコンと名前を出す
            app_id: Some(WINDOW_TITLE.into()),
            titlebar: Some(TitlebarOptions { title: Some(WINDOW_TITLE.into()), ..Default::default() }),
            ..Default::default()
        };
        let opening = cx.open_window(options, move |window, cx| {
            cx.new(|cx| EditorView::new(session, config, woken, window, cx))
        });
        cx.spawn(async move |cx| {
            if let Err(e) = opening.await {
                // ウィンドウが無いと、終わらせる方法も無い。macOS の `quit` は、この関数へ戻らずに成功として終わる
                let alarm = async move { platform::alarm(&format!("Cannot open a window: {e:#}")) };
                cx.background_executor().spawn(alarm).await;
                std::process::exit(1);
            }
        })
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}

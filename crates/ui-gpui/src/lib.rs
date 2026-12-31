//! gpui での描画と入力。編集の規則は持たず、`host::Session` に渡して返ってきた `Frame` を描く。
//!
//! 画面の要らないもの (`layout`、`input::keys`、`speech`、`draw::measure`) は公開し、画面なしで試験する。

#![allow(elided_lifetimes_in_paths, reason = "gpui の Context<Self> は省略して書くのが慣例")]

pub mod draw;
pub mod input;
pub mod layout;
mod place;
pub mod speech;
mod view;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use constants::ui::WINDOW_TITLE;
use futures_channel::mpsc::unbounded;
use gpui::prelude::*;
use gpui::{App, TitlebarOptions, WindowOptions};
use host::{Paths, Session};

use draw::measure::{Board, Ours};
use view::EditorView;

/// ウィンドウを開き、閉じるまで戻らない。開けなければ、わけを知らせて、偽を返す。
pub fn run(paths: Paths, files: Vec<PathBuf>) -> bool {
    let trouble = Rc::<RefCell<Option<String>>>::default();
    let told = trouble.clone();
    let (wake, woken) = unbounded();
    // ウィンドウを作っている間に、裏でファイルを読ませる
    let session = Session::start(&paths, files, Arc::new(move || _ = wake.unbounded_send(())));
    gpui_platform::application().run(move |cx: &mut App| {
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
            titlebar: Some(TitlebarOptions { title: Some(WINDOW_TITLE.into()), ..Default::default() }),
            ..Default::default()
        };
        let opening = cx
            .open_window(options, move |window, cx| cx.new(|cx| EditorView::new(session, woken, window, cx)));
        cx.spawn(async move |cx| {
            if let Err(e) = opening.await {
                // ウィンドウが無いと、終わらせる方法も無い
                *told.borrow_mut() = Some(format!("Cannot open a window: {e:#}"));
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
    let trouble = trouble.take();
    trouble.iter().for_each(|reason| platform::alarm(reason));
    trouble.is_none()
}

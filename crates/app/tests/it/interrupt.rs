//! 自分の写しから `Ctrl+C` を送る。本物の実行ファイルが要るので、ここで確かめる。
#![cfg(windows)]

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use editor::{Order, Reply};
use host::process::control::Control;
use host::process::live;

/// 動いているものだけが終わり、シェルと、いたフォルダは残る。
#[test]
fn an_interrupt_ends_the_program_and_keeps_the_shell() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::create_dir(dir.path().join("sub")).expect("dir");
    let control = Arc::new(Control::default());
    let (sender, replies) = channel();
    let (start, heard) = (dir.path().to_owned(), control.clone());
    thread::spawn(move || {
        let program = Path::new(env!("CARGO_BIN_EXE_elecxide"));
        live::run(&start, Some(program), &heard, |reply, _| _ = sender.send(reply));
    });
    let mut said = String::new();
    let mut until = |word: &str| {
        said.clear();
        while !said.contains(word) {
            match replies.recv_timeout(Duration::from_secs(60)) {
                Ok(Reply::Said(text)) => said.push_str(&text),
                other => panic!("{other:?} の前に {said}"),
            }
        }
    };
    let line = |line: &str| control.tell(Order::Line(line.into()));
    line("cd sub");
    line("ping -n 60 127.0.0.1");
    until("TTL=");
    control.tell(Order::Interrupt);
    line("echo [%cd%]");
    until("sub]");
    line("exit");
}

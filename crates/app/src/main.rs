//! 部品の組み立てだけを行う。
#![windows_subsystem = "windows"]

use std::path::PathBuf;

use host::Paths;
use host::worker::preview::apart::{DRAW, serve};

/// 設定を置くフォルダを変える。別の設定で試すとき用。
const CONFIG_DIR: &str = "--config-dir";

fn main() {
    let current = std::env::current_dir().unwrap_or_else(|_| platform::home_dir());
    let mut config = platform::config_dir();
    let mut files = Vec::new();
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == platform::INTERRUPT {
            let id = args.next().and_then(|id| id.to_str()?.parse().ok());
            std::process::exit(i32::from(!id.is_some_and(platform::send_interrupt)));
        } else if arg == DRAW {
            let language = args.next().unwrap_or_default();
            std::process::exit(serve(&language.to_string_lossy()));
        } else if arg == CONFIG_DIR {
            config = args.next().map_or(config, |dir| current.join(dir));
        } else {
            files.push(PathBuf::from(arg));
        }
    }
    ui_gpui::run(
        Paths { config, home: platform::home_dir(), current, program: std::env::current_exe().ok() },
        files,
    );
}

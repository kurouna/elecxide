mod background;
mod codec;
mod figures;
mod files;
mod folders;
mod input_method;
mod process;
mod repository;
mod search;
mod session;
mod tasks;
mod watcher;

use host::process::control::Control;

/// 始まる前に止めた仕事に渡すもの。
fn stopped() -> Control {
    let control = Control::default();
    control.stop();
    control
}

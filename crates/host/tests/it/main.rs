mod background;
mod clipboard;
mod codec;
mod figures;
mod files;
mod folders;
mod input_method;
mod preview;
mod process;
mod repository;
mod search;
mod session;
mod tasks;
mod watcher;

use std::time::Duration;

use host::process::control::Control;

/// 固まったことを見つけるためだけの待ち時間。通るときは、ここまで待たない。
///
/// ほかの試験と並ぶと、子プロセスは起きるだけで何十秒もかかることがある。速さを確かめるのには使わない。
const LIMIT: Duration = Duration::from_secs(120);
/// 止めなければ終わらないものが動く秒数。`LIMIT` より長いので、待っただけでは終わらない。
const ENDLESS: u32 = 300;

/// 始まる前に止めた仕事に渡すもの。
fn stopped() -> Control {
    let control = Control::default();
    control.stop();
    control
}

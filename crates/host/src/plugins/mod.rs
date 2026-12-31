//! プラグインを読み、動かす。どの仕組みで動くかを選ぶのは、ここだけ。

mod folder;
pub mod within;

use plugin::{Answer, Order, Runtime, readable};
use wasm::Wasm;

use crate::process::control::Control;
use within::within;

/// 動かす仕組み。頼まれるまで作らないので、使わない人には何も増えない。
fn runtime() -> Result<impl Runtime + 'static, String> {
    Wasm::new()
}

pub fn run(order: &Order, control: &Control) -> Answer {
    match order {
        Order::Load { dir } => Answer::Loaded(folder::load(dir, control)),
        Order::Locate { dir } => Answer::Located(folder::locate(dir)),
        // 確かめるのも、本文が大きいと時間が掛かるので、画面のスレッドに残さず、決めた時間の中に入れる
        Order::Run { program, input, limit } => {
            let ran = within(*limit, control, |brake| program.run(input, brake)?.check(input, brake));
            Answer::Ran(ran.map_err(|e| readable(&e)))
        }
    }
}

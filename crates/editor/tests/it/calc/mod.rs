//! 元: elecxzy `keybinds/CalcCommands.test.ts`。計算そのものは `calc` で確かめる。

mod evaluate;
mod every;
mod random;
mod report;
mod rewrite;
mod summary;
mod theory;

use editor::{Bottom, Prefix};
use testkit::Harness;

const NOT_RECTANGULAR: &str = "Calc: this command does not work on a rectangular selection";
const NO_NUMBERS: &str = "Calc: no numbers in the region";

/// 全体を選んで実行する。
fn over(text: &str, command: &str) -> Harness {
    let mut h = select_all(text);
    h.command(command);
    h
}

fn select_all(text: &str) -> Harness {
    Harness::new(&format!("¦{text}|"))
}

/// 前置引数を付けて実行する。
fn with_prefix(h: &mut Harness, prefix: Prefix, command: &str) {
    h.editor.execute(command, Some(prefix), Vec::new(), &mut h.host);
    h.settle();
}

/// 1 行目の 4 桁から本文の終わりまでを、矩形で選ぶ。
fn rectangle(text: &str) -> Harness {
    let mut h = Harness::new(text);
    h.editor.select(Some(4), text.len(), &mut h.host);
    h.keys("C-x Space");
    assert!(h.editor.view().is_rectangle(), "{}", h.state());
    h
}

fn killed(h: &Harness) -> &str {
    h.editor.kill_ring().current().map_or("", |k| &k.text)
}

/// 尋ねている所に出した、断った理由。
fn notice(h: &Harness) -> String {
    if let Bottom::Prompt { notice, .. } = h.frame().bottom {
        notice.unwrap_or_default()
    } else {
        String::new()
    }
}

/// 直前の答え。無ければ空。
fn ans(h: &mut Harness) -> String {
    h.execute("calc", &["ans"]);
    let message = h.message().strip_prefix("ans = ").unwrap_or_default();
    message.split(" (").next().unwrap_or_default().to_owned()
}

//! elecxide との約束 (ABI 1) のとおりに、文字列を受け渡す。中身は `shout.rs`。

mod shout;

use std::sync::{Mutex, PoisonError};

/// 編集器が入力を書く所。
static INPUT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// 約束の版。
#[unsafe(no_mangle)]
pub extern "C" fn abi() -> i32 {
    1
}

/// `len` バイトを書いてよい所を用意し、その番地を返す。
#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: u32) -> u32 {
    let mut input = INPUT.lock().unwrap_or_else(PoisonError::into_inner);
    *input = vec![0; len as usize];
    input.as_ptr().addr() as u32
}

/// 名乗る。
#[unsafe(no_mangle)]
pub extern "C" fn describe() -> u64 {
    answer(shout::describe())
}

/// コマンドを実行する。入力は、`alloc` で用意した所に書かれている。
#[unsafe(no_mangle)]
pub extern "C" fn run(_at: u32, _len: u32) -> u64 {
    let input = INPUT.lock().unwrap_or_else(PoisonError::into_inner);
    answer(match std::str::from_utf8(&input) {
        Ok(input) => shout::run(input),
        Err(_) => r#"{"error":"The input is not UTF-8"}"#.into(),
    })
}

/// 番地を上の 32 ビット、長さを下の 32 ビットに入れる。呼ばれるたびにまっさらなので、返さなくてよい。
fn answer(json: String) -> u64 {
    let json = json.leak();
    (json.as_ptr().addr() as u64) << 32 | json.len() as u64
}

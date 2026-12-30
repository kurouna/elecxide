mod garbage;
mod program;
mod runtime;

use std::sync::Arc;

use plugin::{Brake, Input, Manifest, Output, Program, Runtime};
use wasm::Wasm;

/// 名乗って、決まった JSON を返すだけのプラグイン。`body` は `run` の中身で、返す番地と長さを積む。
fn plugin(output: &str, body: &str) -> String {
    let describe = r#"{"name":"Test","version":"1","commands":[{"name":"test"}]}"#;
    let quoted = |s: &str| s.replace('\\', "\\5c").replace('"', "\\22");
    format!(
        r#"(module
          (memory (export "memory") 2)
          (data (i32.const 16) "{}")
          (data (i32.const 1024) "{}")
          (func (export "abi") (result i32) (i32.const 1))
          (func (export "alloc") (param i32) (result i32) (i32.const 8192))
          (func (export "describe") (result i64) (i64.const {}))
          (func (export "run") (param i32 i32) (result i64) {body}))"#,
        quoted(describe),
        quoted(output),
        packed(16, describe.len() as u64),
    )
}

/// `output` をそのまま返す。
fn saying(output: &str) -> String {
    plugin(output, &format!("(i64.const {})", packed(1024, output.len() as u64)))
}

fn packed(at: u64, len: u64) -> i64 {
    (at << 32 | len).cast_signed()
}

fn input(text: &str) -> Input {
    Input {
        command: "test".into(),
        text: text.into(),
        cursor: 0,
        selection: None,
        file_name: None,
        language: "Text".into(),
    }
}

fn load(file: impl AsRef<[u8]>) -> Result<Arc<dyn Program>, String> {
    Wasm::new().expect("engine").load(file.as_ref())
}

fn describe(file: impl AsRef<[u8]>) -> Result<Manifest, String> {
    load(file)?.describe(&Brake::default())
}

fn run(file: impl AsRef<[u8]>, text: &str) -> Result<Output, String> {
    load(file)?.run(&input(text), &Brake::default())
}

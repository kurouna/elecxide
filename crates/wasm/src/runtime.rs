use std::sync::Arc;

use constants::plugin::MAX_NAMED_IMPORTS;
use plugin::{Program, Runtime};
use wasmtime::{Config, Engine, Module};

use crate::module::{Wat, reason};

/// 読み込みの組。手放すと、ここで読んだプログラムが残っていない限り、使ったメモリはすべて返る。
pub struct Wasm {
    engine: Engine,
}

impl Wasm {
    pub fn new() -> Result<Self, String> {
        let mut config = Config::new();
        config
            // 終わらないものを止める印を、繰り返しごとに見る
            .epoch_interruption(true)
            // 例外の受け口をプロセス全体に足さない。範囲は 1 回ずつ確かめるので少し遅いが、編集器のほかの所に響かない
            .signals_based_traps(false)
            // 上の確かめがあるので、4 GB の場所取りは要らない
            .memory_reservation(0)
            .memory_guard_size(0)
            .wasm_backtrace_max_frames(None)
            // 番地は 32 ビット、メモリは 1 つと約束している
            .wasm_memory64(false)
            .wasm_multi_memory(false);
        Engine::new(&config).map(|engine| Self { engine }).map_err(|e| reason(&e))
    }
}

impl Runtime for Wasm {
    fn reads(&self, extension: &str) -> bool {
        ["wasm", "wat"].iter().any(|known| extension.eq_ignore_ascii_case(known))
    }

    fn load(&self, file: &[u8]) -> Result<Arc<dyn Program>, String> {
        let module = Module::new(&self.engine, file).map_err(|e| reason(&e))?;
        // 中身を動かす前に断る。どの機能を欲しがっているかが、名前で分かる
        let named = module.imports().take(MAX_NAMED_IMPORTS);
        let mut wanted: Vec<_> = named.map(|i| format!("{}.{}", i.module(), i.name())).collect();
        if !wanted.is_empty() {
            let more = module.imports().len() - wanted.len();
            wanted.extend((more > 0).then(|| format!("and {more} more")));
            return Err(format!("It imports {}, but a plugin cannot import anything", wanted.join(", ")));
        }
        Ok(Arc::new(Wat(module)))
    }
}

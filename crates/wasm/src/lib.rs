//! WebAssembly のプラグインを動かす。wasmtime を知るのは、ここだけ。
//!
//! 約束は `docs/PLUGINS.md`。素のモジュールが線形メモリで JSON をやり取りするだけで、外の関数は 1 つも渡さない。
//! だから、プラグインにできるのは計算だけで、ファイルにも通信にも時計にも触れられない。

mod bounds;
mod module;
mod runtime;

pub use module::ABI;
pub use runtime::Wasm;

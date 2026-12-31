//! 1 つのモジュールを、約束どおりに呼ぶ。

use std::fmt;

use constants::plugin::{MAX_MANIFEST_BYTES, MAX_OUTPUT_BYTES};
use plugin::{Brake, Input, Manifest, Output, Program};
use wasmtime::{
    Error, Instance, Memory, Module, Store, Trap, TypedFunc, UpdateDeadline, WasmParams, WasmResults,
};

use crate::bounds::Bounds;

/// 話せる約束の版。
pub const ABI: i32 = 1;

pub(crate) struct Wat(pub Module);

impl fmt::Debug for Wat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Wat")
    }
}

impl Program for Wat {
    fn describe(&self, brake: &Brake) -> Result<Manifest, String> {
        let mut call = Call::new(&self.0, brake)?;
        call.checked()?;
        let describe = call.function::<(), i64>("describe", "() -> i64")?;
        // 実行するときに初めて断るより、読み込むときに分かるほうがよい
        call.function::<i32, i32>("alloc", ALLOC)?;
        call.function::<(i32, i32), i64>("run", RUN)?;
        let said = describe.call(&mut call.store, ()).map_err(|e| reason(&e))?;
        Manifest::from_json(call.read(said, MAX_MANIFEST_BYTES)?)
    }

    fn run(&self, input: &Input, brake: &Brake) -> Result<Output, String> {
        let mut call = Call::new(&self.0, brake)?;
        let alloc = call.function::<i32, i32>("alloc", ALLOC)?;
        let run = call.function::<(i32, i32), i64>("run", RUN)?;
        let json = input.to_json();
        let len = i32::try_from(json.len()).map_err(|_| "The text is too large")?;
        let at = alloc.call(&mut call.store, len).map_err(|e| reason(&e))?;
        call.memory
            .write(&mut call.store, at.cast_unsigned() as usize, json.as_bytes())
            .map_err(|_| "alloc gave a place outside its memory")?;
        // プラグインの中の写しができた後は要らない
        drop(json);
        let said = run.call(&mut call.store, (at, len)).map_err(|e| reason(&e))?;
        Output::from_json(call.read(said, MAX_OUTPUT_BYTES)?)
    }
}

const ALLOC: &str = "(i32) -> i32";
const RUN: &str = "(i32, i32) -> i64";

/// 1 回の呼び出し。まっさらなメモリから始まる。
struct Call {
    store: Store<Bounds>,
    instance: Instance,
    memory: Memory,
}

impl Call {
    fn new(module: &Module, brake: &Brake) -> Result<Self, String> {
        let mut store = Store::new(module.engine(), Bounds);
        store.limiter(|bounds| bounds);
        // 印はエンジンに 1 つで、ほかの呼び出しを止めるときにも進む。自分のブレーキでなければ続ける
        store.set_epoch_deadline(1);
        let pulled = brake.clone();
        store.epoch_deadline_callback(move |_| {
            Ok(if pulled.is_pulled() { UpdateDeadline::Interrupt } else { UpdateDeadline::Continue(1) })
        });
        let engine = module.engine().clone();
        brake.on_pull(move || engine.increment_epoch());
        // `start` は、ここで動く
        let instance = Instance::new(&mut store, module, &[]).map_err(|e| reason(&e))?;
        let memory = instance.get_memory(&mut store, "memory").ok_or("It does not export its memory")?;
        Ok(Self { store, instance, memory })
    }

    /// 約束の版を確かめる。違う版では、ほかの関数の形も違うかもしれないので、先に見る。
    fn checked(&mut self) -> Result<(), String> {
        let abi = self.function::<(), i32>("abi", "() -> i32")?;
        match abi.call(&mut self.store, ()).map_err(|e| reason(&e))? {
            ABI => Ok(()),
            other => Err(format!("It is written for plugin ABI {other}; this editor speaks ABI {ABI}")),
        }
    }

    fn function<P: WasmParams, R: WasmResults>(
        &mut self,
        name: &str,
        shape: &str,
    ) -> Result<TypedFunc<P, R>, String> {
        let found = self.instance.get_typed_func(&mut self.store, name);
        found.map_err(|_| format!("It does not export the function {name}: {shape}"))
    }

    /// 返った番地と長さの所を、`most` バイトまで読む。上の 32 ビットが番地、下が長さ。
    fn read(&self, said: i64, most: usize) -> Result<&str, String> {
        let said = said.cast_unsigned();
        let (at, len) = ((said >> 32) as usize, (said & u64::from(u32::MAX)) as usize);
        if len > most {
            return Err(format!("It returned over {}", size(most)));
        }
        let bytes = at.checked_add(len).and_then(|end| self.memory.data(&self.store).get(at..end));
        let bytes = bytes.ok_or("It returned a place outside its memory")?;
        std::str::from_utf8(bytes).map_err(|_| "It returned text that is not UTF-8".into())
    }
}

/// 人に見せる大きさ。
fn size(bytes: usize) -> String {
    if bytes < 1 << 20 { format!("{} KB", bytes >> 10) } else { format!("{} MB", bytes >> 20) }
}

/// 人に見せる、動かせなかったわけ。
pub(crate) fn reason(e: &Error) -> String {
    match e.downcast_ref::<Trap>() {
        Some(Trap::UnreachableCodeReached) => "It crashed (unreachable)".into(),
        Some(Trap::StackOverflow) => "It ran out of stack".into(),
        Some(Trap::Interrupt) => "It was stopped".into(),
        Some(trap) => format!("It crashed ({trap})"),
        None => format!("{e:#}"),
    }
}

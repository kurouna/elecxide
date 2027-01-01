//! 演出の種類。1 つにつき 1 つのモジュールで、互いを知らない。共通のものは `tools` に置く。
//!
//! 差し替えるときに触るのは、そのモジュールだけ。足すときは、下の 1 行と `lib.rs` の `EFFECTS` の 1 行も。

pub(crate) mod arcane_sigil;
pub(crate) mod cyber_trace;
pub mod elenyan;
pub(crate) mod inferno_flame;
pub(crate) mod kawaii_shower;
pub(crate) mod light_particle;
pub(crate) mod phantom_merge;
pub(crate) mod prismatic_nova;
pub(crate) mod quantum_tunnel;
pub mod slime;
pub(crate) mod star_cat;

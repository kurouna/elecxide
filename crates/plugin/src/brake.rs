//! 動いているものを止める口。

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, OnceLock};

type Bell = Box<dyn Fn() + Send + Sync>;

/// 時間を計る側が引き、動かす側が見る。時計もスレッドも、ここと動かす側は知らない。
#[derive(Clone, Default)]
pub struct Brake(Arc<Parts>);

#[derive(Default)]
struct Parts {
    is_pulled: AtomicBool,
    bell: OnceLock<Bell>,
}

impl Brake {
    pub fn is_pulled(&self) -> bool {
        self.0.is_pulled.load(SeqCst)
    }

    /// 止める。ちょうど見終わったところで引くと見落とされるので、止まるまで何度か引く。
    pub fn pull(&self) {
        self.0.is_pulled.store(true, SeqCst);
        if let Some(ring) = self.0.bell.get() {
            ring();
        }
    }

    /// 引かれるたびに呼ぶものを決める。動いているものに、ブレーキを見に来させる。最初の 1 つだけが効く。
    pub fn on_pull(&self, ring: impl Fn() + Send + Sync + 'static) {
        _ = self.0.bell.set(Box::new(ring));
    }
}

impl fmt::Debug for Brake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Brake({})", self.is_pulled())
    }
}

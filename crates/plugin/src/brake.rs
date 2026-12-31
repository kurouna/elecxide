//! 動いているものを止める口。

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

type Bell = Box<dyn Fn() + Send + Sync>;

/// 時間を計る側が引き、動かす側が見る。時計もスレッドも、ここと動かす側は知らない。
#[derive(Clone, Default)]
pub struct Brake(Arc<Parts>);

#[derive(Default)]
struct Parts {
    is_pulled: AtomicBool,
    bell: Mutex<Option<Bell>>,
}

impl Brake {
    pub fn is_pulled(&self) -> bool {
        self.0.is_pulled.load(SeqCst)
    }

    /// 止める。ちょうど見終わったところで引くと見落とされるので、止まるまで何度か引く。
    pub fn pull(&self) {
        self.0.is_pulled.store(true, SeqCst);
        if let Some(ring) = &*self.bell() {
            ring();
        }
    }

    /// 引かれるたびに呼ぶものを決める。動いているものに、ブレーキを見に来させる。前に決めたものとは入れ替わる。
    pub fn on_pull(&self, ring: impl Fn() + Send + Sync + 'static) {
        let mut bell = self.bell();
        // 決める前に引かれていたら、もう誰も引かないかもしれない
        if self.is_pulled() {
            ring();
        }
        *bell = Some(Box::new(ring));
    }

    fn bell(&self) -> MutexGuard<'_, Option<Bell>> {
        self.0.bell.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl fmt::Debug for Brake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Brake({})", self.is_pulled())
    }
}

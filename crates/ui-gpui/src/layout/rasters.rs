//! 絵を画素にしたものの置き場。何を作り、何を捨てるかだけを決める。
//!
//! 作るのは裏で行うので、大きさが変わった直後は、前の大きさのものを伸び縮みさせて見せる。

use std::sync::{Arc, Weak};

use editor::Picture;

/// 絵と、画面の画素で数えた大きさ。
#[derive(Clone, Debug)]
pub struct Wanted {
    pub picture: Arc<Picture>,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug)]
enum State<T> {
    Making,
    Made(T),
    /// 作れなかった。もう 1 度作っても、大きさを変えても同じ。
    Failed,
}

#[derive(Debug)]
struct Kept<T> {
    /// 文書が手放した絵を、ここで生かしておかない。
    picture: Weak<Picture>,
    width: u32,
    height: u32,
    state: State<T>,
}

impl<T> Kept<T> {
    fn is_of(&self, picture: &Arc<Picture>) -> bool {
        std::ptr::eq(self.picture.as_ptr(), Arc::as_ptr(picture))
    }

    fn is(&self, want: &Wanted) -> bool {
        self.is_of(&want.picture) && (self.width, self.height) == (want.width, want.height)
    }

    fn image(&self) -> Option<&T> {
        if let State::Made(image) = &self.state { Some(image) } else { None }
    }

    fn pixels(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }
}

#[derive(Debug)]
pub struct Rasters<T> {
    /// 使ったのが新しいものほど後ろ。
    kept: Vec<Kept<T>>,
    /// 今の画面に無いものを、取っておく画素の数。
    spare: u64,
}

impl<T> Rasters<T> {
    pub fn new(spare: u64) -> Self {
        Self { kept: Vec::new(), spare }
    }

    /// 今の画面に出すものを伝える。返すのは、作り始めるもの。
    ///
    /// 1 つの絵は 1 度に 1 つの大きさだけを作る。広さを変え続ける間は、できたときに見えている大きさを次に作る。
    pub fn show(&mut self, wanted: &[Wanted]) -> Vec<Wanted> {
        let mut making = Vec::new();
        for want in wanted {
            if let Some(at) = self.kept.iter().position(|kept| kept.is(want)) {
                let used = self.kept.remove(at);
                self.kept.push(used);
            } else if !self.kept.iter().any(|kept| kept.is_of(&want.picture) && kept.image().is_none()) {
                let Wanted { picture, width, height } = want;
                let (picture, state) = (Arc::downgrade(picture), State::Making);
                self.kept.push(Kept { picture, width: *width, height: *height, state });
                making.push(want.clone());
            }
        }
        making
    }

    /// 作り終えた。`None` なら作れなかった。待つ間に要らなくなっていれば、次の `sweep` が返す。
    pub fn made(&mut self, of: Wanted, image: Option<T>) {
        if let Some(kept) = self.kept.iter_mut().find(|kept| kept.is(&of)) {
            kept.state = image.map_or(State::Failed, State::Made);
        }
    }

    /// 見せるもの。その大きさのものがまだ無ければ、同じ絵の、いちばん後に使ったもの。
    pub fn find(&self, want: &Wanted) -> Option<&T> {
        self.kept[self.position(want)?].image()
    }

    fn position(&self, want: &Wanted) -> Option<usize> {
        let made = |is: &dyn Fn(&Kept<T>) -> bool| {
            self.kept.iter().rposition(|kept| kept.image().is_some() && is(kept))
        };
        made(&|kept| kept.is(want)).or_else(|| made(&|kept| kept.is_of(&want.picture)))
    }

    /// 画面に無いものを、古い順に捨てて返す。どの文書にも無くなった絵と、見えている絵のほかの大きさは、取っておかない。
    ///
    /// 前の表示を手放した後に呼ぶ。それまでは、閉じた文書の絵もまだ使われている。
    pub fn sweep(&mut self, wanted: &[Wanted]) -> Vec<T> {
        let shown: Vec<_> = wanted.iter().filter_map(|want| self.position(want)).collect();
        let mut left = self.spare;
        let (mut kept, mut gone) = (Vec::new(), Vec::new());
        for (at, have) in std::mem::take(&mut self.kept).into_iter().enumerate().rev() {
            let is_kept = match have.state {
                State::Making => true,
                State::Failed => have.picture.strong_count() > 0,
                State::Made(_) if shown.contains(&at) => true,
                State::Made(_) => {
                    let is_spare = have.picture.strong_count() > 0
                        && !wanted.iter().any(|want| have.is_of(&want.picture))
                        && have.pixels() <= left;
                    left -= if is_spare { have.pixels() } else { 0 };
                    is_spare
                }
            };
            match have.state {
                _ if is_kept => kept.push(have),
                State::Made(image) => gone.push(image),
                State::Making | State::Failed => {}
            }
        }
        kept.reverse();
        self.kept = kept;
        gone
    }
}

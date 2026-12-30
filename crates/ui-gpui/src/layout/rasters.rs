//! 絵を画素にしたものの置き場。何を作り、何を捨てるかだけを決める。
//!
//! 作るのは裏で行うので、大きさが変わった直後は、前の大きさのものを伸び縮みさせて見せる。

use std::sync::Arc;

use editor::Picture;

/// 絵と、画面の画素で数えた大きさ。
#[derive(Clone, Debug)]
pub struct Wanted {
    pub picture: Arc<Picture>,
    pub width: u32,
    pub height: u32,
}

impl Wanted {
    fn is(&self, other: &Self) -> bool {
        self.is_of(&other.picture) && (self.width, self.height) == (other.width, other.height)
    }

    fn is_of(&self, picture: &Arc<Picture>) -> bool {
        Arc::ptr_eq(&self.picture, picture)
    }

    fn pixels(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }
}

#[derive(Clone, Debug)]
enum State<T> {
    Making,
    Made(T),
    /// 作れなかった。もう 1 度作っても同じ。
    Failed,
}

#[derive(Debug)]
pub struct Rasters<T> {
    /// 使ったのが新しいものほど後ろ。
    kept: Vec<(Wanted, State<T>)>,
    /// 今の画面に無いものを、取っておく画素の数。
    spare: u64,
}

impl<T: Clone> Rasters<T> {
    pub fn new(spare: u64) -> Self {
        Self { kept: Vec::new(), spare }
    }

    /// 今の画面に出すものを伝える。返すのは、作り始めるものと、もう要らないもの。
    pub fn show(&mut self, wanted: &[Wanted]) -> (Vec<Wanted>, Vec<T>) {
        let mut making = Vec::new();
        for want in wanted {
            let known = self.kept.iter().position(|(have, _)| have.is(want));
            let entry = known.map(|i| self.kept.remove(i)).unwrap_or_else(|| {
                making.push(want.clone());
                (want.clone(), State::Making)
            });
            self.kept.push(entry);
        }
        (making, self.sweep(wanted))
    }

    /// 作り終えた。`None` なら作れなかった。待つ間に要らなくなっていれば、それを返す。
    pub fn made(&mut self, of: &Wanted, image: Option<T>) -> Option<T> {
        let Some((_, state)) = self.kept.iter_mut().find(|(have, _)| have.is(of)) else { return image };
        *state = image.map_or(State::Failed, State::Made);
        None
    }

    /// 見せるもの。その大きさのものがまだ無ければ、同じ絵の、いちばん後に使ったもの。
    pub fn find(&self, want: &Wanted) -> Option<&T> {
        let made = |exact: bool| {
            self.kept.iter().rev().find_map(|(have, state)| match state {
                State::Made(image) if have.is(want) || !exact && have.is_of(&want.picture) => Some(image),
                _ => None,
            })
        };
        made(true).or_else(|| made(false))
    }

    /// 画面に無いものを、古い順に捨てる。作っている間の代わりになるものは残す。
    fn sweep(&mut self, wanted: &[Wanted]) -> Vec<T> {
        let is_wanted = |have: &Wanted| wanted.iter().any(|want| have.is(want));
        let making: Vec<_> = self
            .kept
            .iter()
            .filter(|(_, s)| matches!(s, State::Making))
            .map(|(w, _)| w.picture.clone())
            .collect();
        let mut left = self.spare;
        let mut gone = Vec::new();
        let mut kept = Vec::new();
        for (have, state) in std::mem::take(&mut self.kept).into_iter().rev() {
            let fits = have.pixels() <= left;
            if is_wanted(&have) || making.iter().any(|picture| have.is_of(picture)) {
                kept.push((have, state));
            } else if fits {
                left -= have.pixels();
                kept.push((have, state));
            } else if let State::Made(image) = state {
                gone.push(image);
            }
        }
        kept.reverse();
        self.kept = kept;
        gone
    }
}

//! いま何に打っているか。どれか 1 つにしかならないので、キーや文字の行き先が食い違わない。

use crate::input::playback::Playback;
use crate::input::prompt::minibuffer::Minibuffer;
use crate::model::layer::Layer;
use crate::search::isearch::Search;
use crate::search::jump::Jump;
use crate::search::replace::QueryReplace;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Transient {
    pub layers: &'static [Layer],
    /// 使えるキーの説明。
    pub hint: &'static str,
}

#[derive(Debug, Default)]
pub(crate) enum Mode {
    /// 本文。
    #[default]
    Edit,
    /// ミニバッファで引数を尋ねている。
    Prompt(Box<Minibuffer>),
    /// 増分検索。
    Search(Box<Search>),
    /// 問い合わせ置換。
    Replace(Box<QueryReplace>),
    /// ラベルを打って飛ぶ。
    Jump(Box<Jump>),
    /// 編集の履歴を再生している。
    Playback(Box<Playback>),
    /// 続けて押すキーだけを先に受け取る。ほかのキーを押せば終わり、そのキーはいつもどおり働く。
    Transient(Transient),
}

impl Mode {
    /// キーを引く層。後のものほど優先する。
    pub fn layers(&self) -> &'static [Layer] {
        match self {
            Self::Edit => &[Layer::GLOBAL],
            Self::Prompt(_) => &[Layer::GLOBAL, Layer::MINIBUFFER],
            Self::Search(_) => &[Layer::GLOBAL, Layer::SEARCH],
            Self::Replace(r) if r.sweep.is_some() => &[Layer::GLOBAL, Layer::REPLACE, Layer::SWEEP],
            Self::Replace(_) => &[Layer::GLOBAL, Layer::REPLACE],
            Self::Jump(_) => &[Layer::JUMP],
            // キーは、引く前に再生を終える
            Self::Playback(_) => &[],
            Self::Transient(t) => t.layers,
        }
    }

    /// ほかに何も出していないとき、下に出しておく説明。
    pub fn hint(&self) -> &str {
        match self {
            Self::Replace(r) => &r.label,
            Self::Jump(j) => &j.hint,
            Self::Playback(p) => &p.hint,
            Self::Transient(t) => t.hint,
            _ => "",
        }
    }

    pub fn is_edit(&self) -> bool {
        matches!(self, Self::Edit)
    }

    pub fn prompt(&self) -> Option<&Minibuffer> {
        if let Self::Prompt(p) = self { Some(p) } else { None }
    }

    pub fn prompt_mut(&mut self) -> Option<&mut Minibuffer> {
        if let Self::Prompt(p) = self { Some(p) } else { None }
    }

    pub fn search(&self) -> Option<&Search> {
        if let Self::Search(s) = self { Some(s) } else { None }
    }

    pub fn search_mut(&mut self) -> Option<&mut Search> {
        if let Self::Search(s) = self { Some(s) } else { None }
    }

    /// ミニバッファなら閉じて返す。
    pub fn take_prompt(&mut self) -> Option<Minibuffer> {
        match std::mem::take(self) {
            Self::Prompt(p) => Some(*p),
            other => {
                *self = other;
                None
            }
        }
    }

    pub fn take_search(&mut self) -> Option<Search> {
        match std::mem::take(self) {
            Self::Search(s) => Some(*s),
            other => {
                *self = other;
                None
            }
        }
    }

    pub fn take_playback(&mut self) -> Option<Playback> {
        match std::mem::take(self) {
            Self::Playback(p) => Some(*p),
            other => {
                *self = other;
                None
            }
        }
    }

    pub fn take_replace(&mut self) -> Option<QueryReplace> {
        match std::mem::take(self) {
            Self::Replace(r) => Some(*r),
            other => {
                *self = other;
                None
            }
        }
    }
}

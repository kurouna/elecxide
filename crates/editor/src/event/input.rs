//! `Editor` に入るもの。

use std::ops::Range;
use std::path::PathBuf;

use style::Face;

use crate::event::{LoadedFile, OpenError, Renamed, Reply, Request, SaveError, SavedFile, Symbol};
use crate::extension::Edits;
use crate::input::keys::Chord;
use crate::model::buffer::BufferId;
use crate::window::layout::WindowId;
use crate::window::windows::BorderId;

/// 本文の文字の大きさによらない寸法。描く側が決める。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    pub tabs: f32,
    pub mode_line: f32,
    /// いちばん下の、エコー行とミニバッファ。
    pub bottom: f32,
    /// その左右の余白。
    pub bottom_margin: f32,
    /// 本文の左の余白と、上下の余白。
    pub text_margin: f32,
    pub text_edge: f32,
    /// サイドバーの一覧の、1 行の高さと左の余白。
    pub list_line: f32,
    pub list_margin: f32,
}

#[derive(Clone, Debug)]
pub enum Input {
    Key(Chord),
    /// 確定した文字。キーボードからも IME からもここへ来る。
    Text(String),
    /// 変換中の文字。空なら変換は終わり。
    Preedit(Preedit),
    /// 本文を置ける広さ (ピクセル) と、1 行の高さと、ほかの寸法。
    Resize {
        width: f32,
        height: f32,
        line_height: f32,
        sizes: Sizes,
    },
    Click {
        window: WindowId,
        /// ペインの並びと同じ座標。ペインの外なら、いちばん近い段の位置になる。
        x: f32,
        y: f32,
        extend: bool,
        clicks: usize,
    },
    /// ミニバッファの入力欄を押した。`x` はペインの並びと同じ座標で、欄の外なら端になる。
    ClickField {
        x: f32,
    },
    /// 押したまま動かした。ペインの外に出ていれば、`Release` まで、止めていても画面が動き続ける。
    Drag {
        window: WindowId,
        x: f32,
        y: f32,
    },
    /// 選択を引いていたボタンを離した。
    Release,
    /// 段の数 (端数あり)。正なら下へ。カーソルは動かさない。
    Scroll {
        window: WindowId,
        rows: f64,
    },
    /// スクロールバーのつまみ。0 が先頭、1 が末尾。
    ScrollTo {
        window: WindowId,
        progress: f64,
    },
    /// 画面の押せる所。ペインの中のものなら、先にそのペインを選ぶ。
    Press {
        window: Option<WindowId>,
        action: Action,
    },
    /// ミニバッファの候補を、マウスで選ぶ。
    Candidate(Pick),
    /// タブを `to` 番目へ動かす。
    MoveTab {
        buffer: BufferId,
        to: usize,
    },
    /// 境目を `at` (ペインの並びと同じ座標) へ引く。`is_done` は、離したとき。
    DragBorder {
        border: BorderId,
        at: f32,
        is_done: bool,
    },
    /// 境目を標準の所に戻す。
    ResetBorder {
        border: BorderId,
    },
    /// 外からファイルを落とした。
    Drop {
        window: Option<WindowId>,
        paths: Vec<PathBuf>,
    },
    Host(HostEvent),
}

/// 押すと起きること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Command(&'static str),
    Show(BufferId),
    Close(BufferId),
    /// 押したペインの、本文のこの位置にあるリンクを開く。
    Follow(usize),
    /// 押したペインの、この番号の行の全体を見せる。
    Expand(usize),
    /// 押したペインの、この番号のコードを写す。
    CopyCode(usize),
}

/// 候補の選び方。番号は、全体の中のもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// 選ぶだけ。
    Point(usize),
    /// 選んで、確定する。
    Accept(usize),
    /// 1 画面分だけ送る。正なら先へ。
    Turn(i64),
}

/// 変換中の表示。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preedit {
    pub text: String,
    /// 変換の対象になっている文節。
    pub target: Option<Range<usize>>,
    /// エンジンが自分で出す候補 (OS の IME は OS が出すので空)。
    pub candidates: Vec<String>,
    pub selected: Option<usize>,
}

impl Preedit {
    /// 文節の範囲を、文字の切れ目に載せる。外から届くので、文字の途中や外を指すことがある。
    pub(crate) fn checked(mut self) -> Self {
        let text = &self.text;
        let on_text = |t: Range<usize>| text.floor_char_boundary(t.start)..text.floor_char_boundary(t.end);
        self.target =
            self.target.take().filter(|t| t.end <= text.len()).map(on_text).filter(|t| t.start < t.end);
        self
    }
}

/// 使ったか。使わなければ、UI は文字の入力として続ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Handled {
    Yes,
    No,
}

#[derive(Clone, Debug)]
pub enum HostEvent {
    Opened(Request, Result<LoadedFile, OpenError>),
    Saved(Request, Result<SavedFile, SaveError>),
    Renamed(Request, Result<Renamed, String>),
    /// `seq` の版での色。前の色と入れ替える。
    Highlighted {
        buffer: BufferId,
        seq: u64,
        /// 色を調べた言語。別の名前で保存して言語が変わっていれば、使わない。
        language: &'static str,
        spans: Vec<(Range<usize>, Face)>,
    },
    /// `seq` の版での見出し。求められない本文なら `None`。
    Outlined {
        buffer: BufferId,
        seq: u64,
        symbols: Option<Vec<Symbol>>,
    },
    /// 裏の仕事からの返事。`done` なら、これが最後。
    Reply {
        request: Request,
        reply: Reply,
        done: bool,
    },
    /// 外からの編集。
    Edits(Edits),
    Message(String),
    /// 入っている書体の名前。
    Fonts(Vec<String>),
    /// 日本語入力の状態を表す文字。使えなければ `None`。
    InputMethod(Option<String>),
    /// 見張っているフォルダの中で、何かが変わった。
    Touched,
    /// ウィンドウが選ばれたか、ほかへ移ったか。
    Activated(bool),
    CloseRequested,
    /// 裏で動き続ける設定でも、終えるように頼まれた。
    QuitRequested,
}

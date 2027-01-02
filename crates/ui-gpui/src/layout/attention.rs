//! 別のアプリを使っている人に、どう気付いてもらうか。

/// 知らせ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attention {
    /// タスクバーのボタンを光らせる。
    pub flashes: bool,
    /// 通知領域のアイコンから、文を出す。
    pub tells: bool,
}

/// 手前にあれば、もう見えている。アイコンは、隠しておく設定のときにしか無い。
pub fn attention(is_front: bool, has_tray: bool) -> Attention {
    Attention { flashes: !is_front, tells: !is_front && has_tray }
}

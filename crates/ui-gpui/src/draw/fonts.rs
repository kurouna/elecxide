//! 同梱の書体。書体を入れていない PC でも、同じ見た目で始まる。

use std::borrow::Cow;

use gpui::{FontFeatures, TextSystem};

macro_rules! jetbrains_mono {
    ($($style:literal),*) => {
        [$(include_bytes!(concat!("../../../../assets/fonts/jetbrains-mono/JetBrainsMono-", $style, ".ttf")).as_slice()),*]
    };
}

const BUNDLED: [&[u8]; 4] = jetbrains_mono!("Regular", "Bold", "Italic", "BoldItalic");

/// 書体の名前を聞く前に呼ぶ。gpui は、名前で選んだ書体を入っているものより先にここから探す。
pub fn add_bundled(system: &TextSystem) {
    // 読めなくても、入っている書体で描ける
    let _ = system.add_fonts(BUNDLED.map(Cow::Borrowed).to_vec());
}

/// 隣の文字に合わせて形や間を変えない。`->` は `->` のまま見せ、折り返しは 1 文字ずつの幅を足して決める。
pub fn features() -> FontFeatures {
    let off = ["calt", "clig", "liga", "kern"].map(|tag| (tag.to_owned(), 0));
    FontFeatures(off.to_vec().into())
}

//! ローマ字かひらがなで打った問いから、本文で探す言葉を作る。`kisha` で「記者」も「きしゃ」も見つかる。
//!
//! 変換の候補は、外から [`Segment`] として受け取る。どう引くかも、どう探すかも知らない。

mod needles;
mod romaji;

pub use needles::{Query, Segment, is_japanese};

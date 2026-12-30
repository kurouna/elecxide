//! 見えている位置に付けるラベル (avy)。

use crate::model::buffer::BufferId;
use crate::model::marker::Marker;
use crate::window::layout::WindowId;

const LETTERS: &[u8; 26] = b"abcdefghijklmnopqrstuvwxyz";

#[derive(Clone, Debug)]
pub(crate) struct Place {
    pub window: WindowId,
    pub buffer: BufferId,
    pub at: Marker,
}

#[derive(Debug)]
pub(crate) struct Jump {
    places: Vec<(String, Place)>,
    typed: String,
    pub hint: String,
}

impl Jump {
    pub fn new(places: Vec<Place>) -> Self {
        let labels = labels(places.len());
        let hint = format!("Avy: Type label (e.g. {})", labels.first().map_or("", String::as_str));
        Self { places: labels.into_iter().zip(places).collect(), typed: String::new(), hint }
    }

    /// 1 文字打つ。決まれば、その場所。
    pub fn push(&mut self, c: char) -> Option<Place> {
        self.typed.extend(c.to_lowercase());
        if let Some((_, place)) = self.places.iter().find(|(label, _)| *label == self.typed) {
            return Some(place.clone());
        }
        if self.remaining().next().is_some() {
            self.show_typed();
        } else {
            self.typed.clear();
            self.hint = "Avy: No match (reset)".into();
        }
        None
    }

    pub fn pop(&mut self) {
        self.typed.pop();
        self.show_typed();
    }

    fn show_typed(&mut self) {
        self.hint = format!("Avy label: {}-", self.typed);
    }

    /// まだ選べる場所と、ラベルの残りの文字。
    pub fn remaining(&self) -> impl Iterator<Item = (&str, &Place)> {
        self.places.iter().filter_map(|(label, place)| Some((label.strip_prefix(&*self.typed)?, place)))
    }
}

/// 同じ長さの、短いラベル。
fn labels(count: usize) -> Vec<String> {
    let mut length = 1;
    while LETTERS.len().pow(length) < count {
        length += 1;
    }
    let digit = |i: usize, place: u32| char::from(LETTERS[i / LETTERS.len().pow(place) % LETTERS.len()]);
    (0..count).map(|i| (0..length).rev().map(|place| digit(i, place)).collect()).collect()
}

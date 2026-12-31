//! 1 つの段落か見出しか欄の中の、飾りとリンクと画像のある文字。

use document::{Content, Picture, Rich};
use style::Face;

/// 組み立てている途中の文字。
///
/// リンクは重ならない (`Form::links_from` が二分探索で探す)。リンクの中のリンクと、画像の説明の中のリンクと画像は、文字だけを残す。
pub struct Phrase {
    /// 元の本文の行。
    pub line: usize,
    rich: Rich,
    images: Vec<Image>,
    gap: Gap,
    /// 始めたが、まだ文字の無い飾り。`Rich::spans` の番号。
    waiting: Vec<usize>,
    is_in_link: bool,
    /// 始めた画像の、代わりの文字の始まり。
    image: Option<usize>,
}

struct Image {
    /// 本文の中の、代わりの文字。
    start: usize,
    end: usize,
    source: String,
}

/// 次の文字の前に置くもの。文字が来なければ、置かない。
#[derive(Clone, Copy, Default)]
enum Gap {
    #[default]
    None,
    Space,
    /// 書いた人が折っただけの所。
    Fold,
    Lines(usize),
}

/// 始めた飾り。`Phrase::end` に渡して終える。
pub enum Open {
    Face(usize),
    Link {
        span: usize,
        to: String,
    },
    /// `span` は、画像を開くリンク。リンクの中の画像には無い。
    Image {
        span: Option<usize>,
        source: String,
    },
    /// 文字だけを残すもの。
    Nothing,
}

impl Phrase {
    pub fn new(line: usize) -> Self {
        Self {
            line,
            rich: Rich::default(),
            images: Vec::new(),
            gap: Gap::None,
            waiting: Vec::new(),
            is_in_link: false,
            image: None,
        }
    }

    /// 書かれたままの文字。
    ///
    /// `&#13;` のように番号で書くと、本文の改行をそろえた後にも CR が出てくる。文字の入口はここだけなので、ここでそろえる。
    pub fn text(&mut self, text: &str) {
        let Some(first) = text.chars().next() else { return };
        self.settle(if first == '\r' { '\n' } else { first });
        if text.contains('\r') {
            self.rich.text.push_str(&text::normalize_newlines(text.to_owned()));
        } else {
            self.rich.text.push_str(text);
        }
    }

    /// 続いた空白を 1 つにまとめる。行の間は、日本語なら空白を入れない。
    pub fn flow(&mut self, text: &str) {
        let mut rest = text;
        while !rest.is_empty() {
            let word = rest.trim_start_matches(is_space);
            let space = &rest[..rest.len() - word.len()];
            if !space.is_empty() {
                self.space(space.contains('\n'));
            }
            let end = word.find(is_space).unwrap_or(word.len());
            self.text(&word[..end]);
            rest = &word[end..];
        }
    }

    pub fn space(&mut self, is_folded: bool) {
        self.gap = match self.gap {
            Gap::None | Gap::Space if is_folded => Gap::Fold,
            Gap::None => Gap::Space,
            gap => gap,
        };
    }

    /// 次の文字を、新しい行に置く。
    pub fn break_line(&mut self) {
        self.gap = match self.gap {
            Gap::Lines(count) => Gap::Lines(count + 1),
            _ => Gap::Lines(1),
        };
    }

    /// 間を置く。待っている飾りは、間の後ろから始める。
    fn settle(&mut self, next: char) {
        let text = &mut self.rich.text;
        let before = text.len();
        match (std::mem::take(&mut self.gap), text.chars().next_back()) {
            (Gap::None, _) | (_, None) => {}
            (Gap::Fold, Some(last)) if text::joins_without_space(last) && text::joins_without_space(next) => {
            }
            (Gap::Space | Gap::Fold, _) => text.push(' '),
            (Gap::Lines(count), _) => text.extend(std::iter::repeat_n('\n', count)),
        }
        let after = text.len();
        self.image = self.image.map(|start| if start == before { after } else { start });
        for span in self.waiting.drain(..) {
            let at = &mut self.rich.spans[span].0;
            if at.start == before {
                *at = after..after;
            }
        }
    }

    pub fn begin(&mut self, face: Face) -> Open {
        Open::Face(self.begin_span(face))
    }

    /// 先に場所を取るので、内側の飾りほど後ろ (手前) に並ぶ。
    fn begin_span(&mut self, face: Face) -> usize {
        let span = self.rich.spans.len();
        let at = self.rich.text.len();
        self.rich.spans.push((at..at, face));
        self.waiting.push(span);
        span
    }

    pub fn begin_link(&mut self, to: String) -> Open {
        if self.is_in_link || self.image.is_some() {
            return Open::Nothing;
        }
        self.is_in_link = true;
        Open::Link { span: self.begin_span(Face::Link), to }
    }

    pub fn begin_image(&mut self, source: String) -> Open {
        if self.image.is_some() {
            return Open::Nothing;
        }
        self.image = Some(self.rich.text.len());
        let span = (!self.is_in_link).then(|| self.begin_span(Face::Link));
        Open::Image { span, source }
    }

    pub fn end(&mut self, open: Open) {
        match open {
            Open::Face(span) => self.end_span(span),
            Open::Link { span, to } => {
                self.is_in_link = false;
                self.end_link(span, to);
            }
            Open::Image { span, source } => {
                if self.image == Some(self.rich.text.len()) {
                    self.text(&name_of(&source));
                }
                let start = self.image.take().unwrap_or(self.rich.text.len());
                if let Some(span) = span {
                    self.end_link(span, source.clone());
                }
                self.images.push(Image { start, end: self.rich.text.len(), source });
            }
            Open::Nothing => {}
        }
    }

    fn end_span(&mut self, span: usize) {
        self.rich.spans[span].0.end = self.rich.text.len();
    }

    fn end_link(&mut self, span: usize, to: String) {
        self.end_span(span);
        let at = self.rich.spans[span].0.clone();
        if !at.is_empty() {
            self.rich.links.push((at, to));
        }
    }

    pub fn image(&mut self, source: String, label: &str) {
        let label = match label.split_whitespace().collect::<Vec<_>>().join(" ") {
            label if label.is_empty() => name_of(&source),
            label => label,
        };
        self.settle(label.chars().next().unwrap_or(' '));
        let image = self.begin_image(source);
        self.text(&label);
        self.end(image);
    }

    /// 画像の代わりの文字を除いたもの。
    pub fn words(&self) -> String {
        let mut words = String::new();
        let mut covered = 0;
        for image in &self.images {
            words.push_str(&self.rich.text[covered..image.start]);
            covered = image.end;
        }
        words + &self.rich.text[covered..]
    }

    /// 飾りは、すべて終えてあること。
    pub fn rich(mut self) -> Rich {
        self.rich.spans.retain(|(at, _)| !at.is_empty());
        self.rich
    }

    /// 段落の中身。画像だけの段落なら、その画像。空なら何も無い。
    pub fn contents(self) -> Option<Content> {
        if !self.images.is_empty() && self.words().trim().is_empty() {
            let images = self.images.iter().map(|image| image.source.clone()).collect();
            return Some(Content::Figure { images, text: self.rich() });
        }
        let rich = self.rich();
        (!rich.is_blank()).then_some(Content::Paragraph(rich))
    }
}

/// HTML で、まとめてよい空白。全角の空白と、折れない空白は残す。
pub fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}')
}

fn name_of(source: &str) -> String {
    if Picture::is_embedded(source) {
        return "image".into();
    }
    source.rsplit(['/', '\\']).find(|s| !s.trim().is_empty()).unwrap_or("image").to_owned()
}

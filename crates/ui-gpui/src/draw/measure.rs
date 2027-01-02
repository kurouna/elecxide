use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::{Deref, Range};
use std::rc::Rc;
use std::time::Duration;

use constants::ui::{
    ADVANCE_CACHE_MAX, BAR_FONT_SIZE, BAR_LINE_HEIGHT, BORDER, FIELD_FONT_SIZE, FIELD_LINE_HEIGHT,
    LINE_HEIGHT, LIST_FONT_SIZE, LIST_LINE_HEIGHT,
};
use editor::{DateTime, Host, TextMeasure, Typeface, grapheme_start};
use gpui::{
    App, ClipboardItem, Font, FontFallbacks, FontStyle, FontWeight, Global, Hsla, Pixels, ShapedLine,
    StrikethroughStyle, TextRun, UnderlineStyle, WindowTextSystem, black, font, px,
};
use host::clipboard::Clipboard;
use settings::Settings;
use style::Style;

use crate::draw::fonts::{existing, features};
use crate::layout::glyphs::Glyphs;
use crate::layout::places::Places;

/// 文字の組み方。
#[derive(Clone)]
pub struct Shaper {
    text_system: Rc<WindowTextSystem>,
    font: Font,
    font_size: Pixels,
    pub line_height: f32,
    /// 先頭の書体の、文字の並ぶ線から上と下の高さ。どの段も、これだけの段の線にそろえる。
    reach: (f32, f32),
    tab_width: usize,
}

/// 文字の組み方と、その実測の控え。
#[derive(Clone)]
pub struct Metrics {
    shaper: Shaper,
    /// 測ったことのある書記素の幅。写しどうしで共有する。
    advances: Rc<RefCell<HashMap<String, f32>>>,
    /// 入っている書体の名前。
    installed: Rc<[String]>,
    /// `of` で選んだ書体。
    chosen: Rc<[String]>,
    /// バッファの書体に替えたもの。写しどうしで共有する。
    others: Rc<RefCell<HashMap<Vec<String>, Self>>>,
    /// 帯、ミニバッファ、サイドバーの一覧の書体に替えたもの。これ自身がそうなら `None`。
    fixed: Option<[Rc<Self>; 3]>,
}

/// 入っているものを、前にあるものから順に使う。先頭に無い文字は、続く書体で出す。
fn font_of(system: &WindowTextSystem, installed: &[String], names: Vec<String>) -> Font {
    let mut families = existing(system, installed, names).into_iter();
    let mut font = font(families.next().unwrap_or_default());
    font.features = features();
    font.fallbacks = Some(FontFallbacks::from_fonts(families.collect()));
    font
}

/// 選んだ書体の後に、標準のものを続ける。
fn with_standard(chosen: &[String]) -> Vec<String> {
    let standard = settings::FONTS.iter().chain(platform::FONTS.mono).map(|f| (*f).to_owned());
    chosen.iter().cloned().chain(standard).collect()
}

fn reach_of(shaped: &ShapedLine) -> (f32, f32) {
    (shaped.ascent.into(), shaped.descent.into())
}

/// gpui が文字を並べる線の、段の上からの高さ。
fn baseline((ascent, descent): (f32, f32), line_height: f32) -> f32 {
    (line_height - ascent - descent) / 2. + ascent
}

/// 組んだ段の、文字の位置。gpui の `x_for_index` は、右から左へ書く文字の位置を間違える。
pub fn places(shaped: &ShapedLine) -> Places {
    let glyphs = shaped.runs.iter().flat_map(|run| run.glyphs.iter());
    // 結合した絵文字などは、書体によっては何枚かの絵で描かれる
    let glyphs = glyphs.map(|g| (grapheme_start(&shaped.text, g.index), g.position.x.into()));
    Places::new(&shaped.text, shaped.width().into(), glyphs)
}

impl Shaper {
    fn with_reach(self) -> Self {
        // 書体そのものの寸法は、組んだ段の寸法と下の符号が違うので、実際に組んで測る
        let shaped = self.shape("0", &[(1, Style::default())], black());
        Self { reach: reach_of(&shaped), ..self }
    }

    /// 大きさだけを替えたもの。段の高さは変えない。
    ///
    /// 段を描くたびに呼ぶ。組むだけで測らないので、実測の控えは持たせない。
    pub fn scaled(&self, size: f32) -> Cow<'_, Self> {
        if size == 1. {
            return Cow::Borrowed(self);
        }
        // 書体の寸法は大きさに比例する。見出しを描くたびに測り直さない
        let reach = (self.reach.0 * size, self.reach.1 * size);
        Cow::Owned(Self { font_size: self.font_size * size, reach, ..self.clone() })
    }

    pub fn glyphs<'a>(&self, line: &'a str) -> Glyphs<'a> {
        Glyphs::new(line, self.tab_width)
    }

    /// 見た目ごとの長さ (描く文字列のバイト数) を付けて組む。
    pub fn shape(&self, text: &str, runs: &[(usize, Style)], color: Hsla) -> ShapedLine {
        let runs = runs.iter().filter(|(len, _)| *len > 0).map(|(len, style)| self.run(*len, *style, color));
        let runs: Vec<_> = runs.collect();
        self.text_system.shape_line(text.to_owned().into(), self.font_size, &runs, None)
    }

    /// 同じ見た目で続く文字。色の無いものは `color` で描く。
    pub fn run(&self, len: usize, style: Style, color: Hsla) -> TextRun {
        let mut font = self.font.clone();
        if style.bold {
            font.weight = FontWeight::BOLD;
        }
        if style.italic {
            font.style = FontStyle::Italic;
        }
        let color = style.color.map_or(color, |c| gpui::rgba(c.0).into());
        let (thickness, line) = (px(BORDER), Some(color));
        let underline = style.underline.then_some(UnderlineStyle { thickness, color: line, wavy: false });
        let strikethrough = style.strike.then_some(StrikethroughStyle { thickness, color: line });
        TextRun { len, font, color, background_color: None, underline, strikethrough }
    }

    /// 段の文字の線を、ほかの段とそろえるために下げる量。
    ///
    /// gpui は、その段に出てきた書体の高さで線を決める。そのままでは、日本語を 1 文字打つだけで段が動く。
    pub fn drop_of(&self, shaped: &ShapedLine) -> f32 {
        baseline(self.reach, self.line_height) - baseline(reach_of(shaped), self.line_height)
    }

    /// 大きさだけを替えて、飾りなしで組む。
    pub fn shape_at(&self, font_size: Pixels, text: &str) -> ShapedLine {
        Self { font_size, ..self.clone() }.shape(text, &[(text.len(), Style::default())], black())
    }
}

impl Deref for Metrics {
    type Target = Shaper;

    fn deref(&self) -> &Shaper {
        &self.shaper
    }
}

impl Metrics {
    /// 設定の書体で組む。
    pub fn new(text_system: Rc<WindowTextSystem>, installed: Rc<[String]>, settings: &Settings) -> Self {
        let make = |names, font_size: f32, line_height, fixed| {
            let shaper = Shaper {
                font: font_of(&text_system, &installed, names),
                text_system: text_system.clone(),
                font_size: px(font_size),
                line_height,
                reach: (0., 0.),
                tab_width: settings.tab_width,
            };
            let (advances, chosen, others) = Default::default();
            Self {
                shaper: shaper.with_reach(),
                advances,
                installed: installed.clone(),
                chosen,
                others,
                fixed,
            }
        };
        let fix = |names: &[&str], font_size, line_height| {
            Rc::new(make(names.iter().map(|f| (*f).to_owned()).collect(), font_size, line_height, None))
        };
        let bars = fix(platform::FONTS.bars, BAR_FONT_SIZE, BAR_LINE_HEIGHT);
        let field = fix(platform::FONTS.mono, FIELD_FONT_SIZE, FIELD_LINE_HEIGHT);
        let list = fix(platform::FONTS.mono, LIST_FONT_SIZE, LIST_LINE_HEIGHT);
        let font_size = settings.font_size as f32;
        let line_height = (font_size * LINE_HEIGHT).round();
        make(with_standard(&settings.fonts), font_size, line_height, Some([bars, field, list]))
    }

    /// 書体を替えたもの。帯、ミニバッファ、一覧は、本文の書体と大きさを替えても変わらない。
    pub fn of(&self, typeface: Typeface<'_>) -> Self {
        match (typeface, &self.fixed) {
            (Typeface::Text(families), _) => self.of_families(families),
            (Typeface::Bars, Some([bars, ..])) => (**bars).clone(),
            (Typeface::Field, Some([_, field, _])) => (**field).clone(),
            (Typeface::List, Some([.., list])) => (**list).clone(),
            (Typeface::Bars | Typeface::Field | Typeface::List, None) => self.clone(),
        }
    }

    /// 無い文字は、元の書体で出す。空なら今のまま。
    fn of_families(&self, families: &[String]) -> Self {
        if families.is_empty() || *self.chosen == *families {
            return self.clone();
        }
        let make = || {
            let names = families.iter().cloned().chain(self.families()).collect();
            let font = font_of(&self.text_system, &self.installed, names);
            let (chosen, advances, others) = (families.into(), Rc::default(), Rc::default());
            let shaper = Shaper { font, ..self.shaper.clone() }.with_reach();
            Self { shaper, chosen, advances, others, ..self.clone() }
        };
        self.others.borrow_mut().entry(families.to_owned()).or_insert_with(make).clone()
    }

    /// 使う順に並べた書体。
    fn families(&self) -> Vec<String> {
        let fallbacks = self.font.fallbacks.iter().flat_map(|f| f.fallback_list().iter().cloned());
        [self.font.family.to_string()].into_iter().chain(fallbacks).collect()
    }

    /// 同じ組み方か。
    pub fn is(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.others, &other.others)
    }

    fn plain(&self, glyphs: &Glyphs<'_>) -> ShapedLine {
        self.shape(&glyphs.text, &[(glyphs.text.len(), Style::default())], black())
    }
}

impl TextMeasure for Metrics {
    fn x_at(&self, line: &str, byte: usize) -> f32 {
        let glyphs = self.glyphs(line);
        places(&self.plain(&glyphs)).x_at(glyphs.to_shown(byte))
    }

    fn width(&self, line: &str) -> f32 {
        self.plain(&self.glyphs(line)).width().into()
    }

    fn strong_width(&self, line: &str) -> f32 {
        let glyphs = self.glyphs(line);
        let bold = Style { bold: true, ..Style::default() };
        self.shape(&glyphs.text, &[(glyphs.text.len(), bold)], black()).width().into()
    }

    fn span(&self, line: &str, range: Range<usize>) -> (f32, f32) {
        let glyphs = self.glyphs(line);
        places(&self.plain(&glyphs)).span(&(glyphs.to_shown(range.start)..glyphs.to_shown(range.end)))
    }

    fn byte_at(&self, line: &str, x: f32) -> usize {
        let glyphs = self.glyphs(line);
        match places(&self.plain(&glyphs)).at_x(x.max(0.)) {
            Some(shown) => glyphs.to_source(shown),
            None => line.len(),
        }
    }

    fn advance(&self, grapheme: &str) -> f32 {
        if let Some(width) = self.advances.borrow().get(grapheme) {
            return *width;
        }
        let width = self.width(grapheme);
        let mut advances = self.advances.borrow_mut();
        if advances.len() >= ADVANCE_CACHE_MAX {
            advances.clear();
        }
        advances.insert(grapheme.to_owned(), width);
        width
    }

    fn in_typeface(&self, typeface: Typeface<'_>) -> Option<Rc<dyn TextMeasure>> {
        // 段を描くたびに呼ばれるので、決まった書体は作り直さない
        Some(match (typeface, &self.fixed) {
            (Typeface::Text(&[]), _) => return None,
            (Typeface::Bars, Some([bars, ..])) => bars.clone(),
            (Typeface::Field, Some([_, field, _])) => field.clone(),
            (Typeface::List, Some([.., list])) => list.clone(),
            _ => Rc::new(self.of(typeface)),
        })
    }
}

/// OS のクリップボードの使い方。
pub(crate) enum Board {
    /// 裏で読み書きする。
    Behind(Clipboard),
    /// 裏から使える口の無い OS。gpui のものを、画面のスレッドで使う。
    Here(Ours),
}

impl Global for Board {}

impl Board {
    pub fn of_os() -> Self {
        Clipboard::of_os().map_or_else(|| Self::Here(Ours::default()), Self::Behind)
    }
}

/// 自分で最後に写した文字。中身が替わったかを OS に聞けないので、同じ文字なら自分のものと見る。
///
/// 自分のものをほかのアプリのものと取り違えると、`yank-pop` で選び直した後の `yank` が、前のものに戻る。
#[derive(Default)]
pub struct Ours(Option<String>);

impl Ours {
    pub fn wrote(&mut self, text: &str) {
        self.0 = Some(text.to_owned());
    }

    /// クリップボードの中身のうち、ほかのアプリが写したもの。
    pub fn others(&self, text: Option<String>) -> Option<String> {
        text.filter(|text| self.0.as_ref() != Some(text))
    }
}

/// 編集器に貸す外の世界。
pub(crate) struct UiHost<'a> {
    pub metrics: &'a Metrics,
    pub cx: &'a mut App,
}

impl TextMeasure for UiHost<'_> {
    fn x_at(&self, line: &str, byte: usize) -> f32 {
        self.metrics.x_at(line, byte)
    }

    fn width(&self, line: &str) -> f32 {
        self.metrics.width(line)
    }

    fn strong_width(&self, line: &str) -> f32 {
        self.metrics.strong_width(line)
    }

    fn span(&self, line: &str, range: Range<usize>) -> (f32, f32) {
        self.metrics.span(line, range)
    }

    fn byte_at(&self, line: &str, x: f32) -> usize {
        self.metrics.byte_at(line, x)
    }

    fn advance(&self, grapheme: &str) -> f32 {
        self.metrics.advance(grapheme)
    }

    fn in_typeface(&self, typeface: Typeface<'_>) -> Option<Rc<dyn TextMeasure>> {
        self.metrics.in_typeface(typeface)
    }
}

impl Host for UiHost<'_> {
    fn clipboard(&mut self) -> Option<String> {
        match self.cx.global::<Board>() {
            Board::Behind(clipboard) => clipboard.read_others(),
            Board::Here(ours) => ours.others(self.cx.read_from_clipboard()?.text()),
        }
    }

    fn set_clipboard(&mut self, text: &str) {
        match self.cx.global_mut::<Board>() {
            Board::Behind(clipboard) => clipboard.write(text.to_owned()),
            Board::Here(ours) => {
                ours.wrote(text);
                self.cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
            }
        }
    }

    fn now(&self) -> DateTime {
        host::now()
    }

    fn local_time(&self, time: &str) -> Option<DateTime> {
        host::local_time(time)
    }

    fn uptime(&self) -> Duration {
        host::uptime()
    }

    fn seed(&self) -> u64 {
        host::seed()
    }
}

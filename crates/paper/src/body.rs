//! 文書の木を、HTML の木にする。

use constants::paper::{COLUMN, COLUMNS, MAX_PICTURES_BYTES};
use document::{Align, Block, Content, Item, Picture, PictureFormat, Rich, TableRow};
use style::Theme;

use crate::Load;
use crate::inline::{self, escape};

pub(crate) struct Writer<'a> {
    out: String,
    load: Load<'a>,
    theme: Theme,
    /// あとどれだけ絵を書き込めるか。
    room: usize,
}

impl<'a> Writer<'a> {
    pub fn new(load: Load<'a>) -> Self {
        let theme = Theme::named(constants::paper::THEME);
        Self { out: String::new(), load, theme, room: MAX_PICTURES_BYTES }
    }

    pub fn done(self) -> String {
        self.out
    }

    pub fn plain(&mut self, text: &str) {
        self.wrap("<pre class=\"plain\">", "</pre>", |w| w.verbatim(text, &[]));
    }

    pub fn blocks(&mut self, blocks: &[Block]) {
        blocks.iter().for_each(|block| self.block(block));
    }

    fn block(&mut self, block: &Block) {
        let names: String =
            block.ids.iter().map(|id| format!("<span id=\"{}\"></span>", escape(id))).collect();
        // 見出しは次のページへ送られることがある。外に置くと、行き先が前のページに残る
        let is_heading = matches!(block.content, Content::Heading { .. });
        self.out += if is_heading { "" } else { &names };
        match &block.content {
            Content::Heading { level, text } => {
                let level = level.clamp(&1, &6);
                self.wrap(&format!("<h{level}>{names}"), &format!("</h{level}>"), |w| w.rich(text));
            }
            Content::Paragraph(text) | Content::Figure { text, .. } => {
                self.wrap("<p>", "</p>", |w| w.rich(text));
            }
            Content::Code { text, spans, .. } => {
                self.wrap("<pre>", "</pre>", |w| w.verbatim(text, spans));
            }
            Content::Quote(blocks) => self.wrap("<blockquote>", "</blockquote>", |w| w.blocks(blocks)),
            Content::Group(blocks) => self.blocks(blocks),
            Content::List { first, is_loose, items } => self.list(*first, *is_loose, items),
            Content::Table { columns, rows } => self.table(columns, rows),
            Content::Picture(picture) => self.picture(picture),
            Content::Notice(reason) => self.notice(reason),
            Content::Rule => self.out += "<hr>\n",
        }
    }

    fn wrap(&mut self, open: &str, close: &str, inside: impl FnOnce(&mut Self)) {
        self.out += open;
        inside(self);
        self.out += close;
        self.out.push('\n');
    }

    fn rich(&mut self, rich: &Rich) {
        inline::write(&mut self.out, &rich.text, &rich.spans, &rich.links, &self.theme);
    }

    /// `<pre>` の中身。直後の改行は読み飛ばされるので、1 つ足しておく。
    fn verbatim(&mut self, text: &str, spans: &[(std::ops::Range<usize>, style::Face)]) {
        self.out.push('\n');
        inline::write(&mut self.out, text, spans, &[], &self.theme);
    }

    fn list(&mut self, first: Option<u64>, is_loose: bool, items: &[Item]) {
        let class = if is_loose { "" } else { " class=\"tight\"" };
        let (open, close) = match first {
            Some(first) => (format!("<ol{class} start=\"{first}\">\n"), "</ol>"),
            None => (format!("<ul{class}>\n"), "</ul>"),
        };
        self.wrap(&open, close, |w| {
            for item in items {
                let open = match item.check {
                    Some(true) => "<li class=\"done\">",
                    Some(false) => "<li class=\"open\">",
                    None => "<li>",
                };
                w.wrap(open, "</li>", |w| w.blocks(&item.blocks));
            }
        });
    }

    fn table(&mut self, columns: &[Align], rows: &[TableRow]) {
        let widths = least_widths(columns.len(), rows);
        self.wrap("<table>\n", "</table>", |w| {
            for (n, row) in rows.iter().enumerate() {
                let (cell, before, after) = match n {
                    0 => ("th", "<thead>", "</thead>\n<tbody>"),
                    _ => ("td", "", ""),
                };
                w.out += before;
                w.wrap("<tr>", "</tr>", |w| {
                    for ((align, text), width) in columns.iter().zip(&row.cells).zip(&widths) {
                        let align = match align {
                            Align::Left => "left",
                            Align::Center => "center",
                            Align::Right => "right",
                        };
                        // 幅は、初めの行で決まる
                        let style =
                            if n == 0 { format!(" style=\"min-width:{width}ch\"") } else { String::new() };
                        let open = format!("<{cell} class=\"{align}\"{style}>");
                        w.wrap(&open, &format!("</{cell}>"), |w| w.rich(text));
                    }
                });
                w.out += after;
            }
            w.out += if rows.is_empty() { "" } else { "</tbody>\n" };
        });
    }

    fn notice(&mut self, reason: &str) {
        self.out += &format!("<p class=\"notice\">{}</p>\n", escape(reason));
    }

    fn picture(&mut self, picture: &Picture) {
        let kind = match picture.format {
            PictureFormat::Svg { .. } => "image/svg+xml",
            PictureFormat::Png => "image/png",
            PictureFormat::Jpeg => "image/jpeg",
            PictureFormat::Gif => "image/gif",
            PictureFormat::Webp => "image/webp",
        };
        let Some(bytes) = (self.load)(picture) else { return self.notice("Cannot read a picture") };
        let Some(room) = self.room.checked_sub(bytes.len()) else {
            return self.notice("Too many pictures to put on paper");
        };
        self.room = room;
        let Picture { width, height, .. } = picture;
        let source = Picture::embed(kind, &bytes);
        self.out += &format!("<p><img width=\"{width:.0}\" height=\"{height:.0}\" src=\"{source}\"></p>\n");
    }
}

/// それぞれの列に残す幅 (半角の数)。
///
/// 長い文字はどこででも折る。それだけだと、隣に長い文のある短い列が、1 文字ずつに折れるまで縮む。
fn least_widths(columns: usize, rows: &[TableRow]) -> Vec<usize> {
    let most = COLUMN.min(COLUMNS / columns.max(1));
    // 大文字は幅が広い。太字とコードの分の余裕も 1 つ足す
    let capitals = |text: &str| text.chars().filter(|c| c.is_uppercase()).count();
    let width = |cell: &Rich| text::display_width(&cell.text, 1) + capitals(&cell.text) / 2 + 1;
    let widest = |n: usize| rows.iter().filter_map(|row| row.cells.get(n)).map(width).max();
    (0..columns).map(|n| widest(n).unwrap_or_default().min(most)).collect()
}

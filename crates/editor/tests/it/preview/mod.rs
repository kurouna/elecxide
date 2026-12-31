//! 書式のある文書のプレビュー。
//! 元: elecxzy `components/previews/MarkdownPreview.dom.test.ts`, `utils/markdownPreviewHtml.test.ts`,
//! `utils/previewScrollSync.test.ts`

mod follow;
mod html;
mod links;
mod paper;
mod pictures;
mod rows;
mod source;

use editor::{Input, WindowFrame};
use testkit::{Harness, SIZES, root};

/// 元を開き、そのプレビューを見せる。`columns` は、文字を置ける桁。
fn preview(columns: usize, height: usize, source: &str) -> Harness {
    let mut h = Harness::default();
    resize(&mut h, columns, height);
    open(&mut h, "a.md", source);
    h.keys("C-c v");
    h
}

/// `Harness::open` と違って、`|` もそのまま入れる。
fn open(h: &mut Harness, name: &str, source: &str) {
    h.write(name, source);
    h.editor.open(root().join(name));
    h.settle();
}

/// 余白 (左 1、右 2) とカーソルの 1 桁を足した幅にする。
fn resize(h: &mut Harness, columns: usize, height: usize) {
    let _ = h.send(Input::Resize {
        width: columns as f32 + 4.,
        height: height as f32 + 3.,
        line_height: 1.,
        sizes: SIZES,
    });
}

fn window(h: &Harness) -> WindowFrame {
    let focus = h.window();
    h.frame().windows.into_iter().find(|w| w.id == focus).expect("focused")
}

/// 段を、文字を置いた桁のとおりに並べたもの。コードの地は `▒`、縦の線は `│`、下の線は後ろに `_` を付ける。
fn drawn(h: &Harness) -> Vec<String> {
    window(h).rows.iter().map(draw).collect()
}

fn draw(row: &editor::Row) -> String {
    use editor::StrokeKind::{Bottom, Fill, Middle};
    let mut cells: Vec<String> = Vec::new();
    let mut put = |x: f32, width: usize, s: &str| {
        let x = x.round() as usize;
        cells.resize(cells.len().max(x + width.max(1)), " ".into());
        cells[x] = s.into();
        (1..width).for_each(|i| cells[x + i] = String::new());
    };
    for stroke in &row.strokes {
        match stroke.kind {
            Fill if stroke.width < 1. => put(stroke.x, 1, "│"),
            Fill => (0..stroke.width as usize).for_each(|i| put(stroke.x + i as f32, 1, "▒")),
            Middle => (0..stroke.width as usize).for_each(|i| put(stroke.x + i as f32, 1, "─")),
            Bottom => {}
        }
    }
    for (part, x) in row.arrangement.parts(row.text.len()) {
        let mut x = x;
        for c in row.text[part].chars().filter(|c| *c != '\t') {
            let width = editor::char_width(c, 0, 4);
            put(x, width, &c.to_string());
            x += width as f32 * row.arrangement.size;
        }
    }
    let line = if row.strokes.iter().any(|s| s.kind == Bottom) { "_" } else { "" };
    cells.concat().trim_end().to_owned() + line
}

mod align;
mod fill;
mod indent;
mod lines;
mod rectangle;

use text::Text;
use transform::Edits;

fn apply(source: &str, edits: &Edits) -> String {
    let mut text = Text::from(source);
    text.edit(edits);
    text.to_string()
}

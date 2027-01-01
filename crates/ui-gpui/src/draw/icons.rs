//! 埋め込んだ絵。どれも 1 色の線画で、色は描くときに決める。

use editor::{FileKind, Icon};
use style::Face;

/// 絵の名前と中身。描いた画素は、gpui が名前と大きさごとに 1 度だけ作って使い回す。
pub type Drawing = (&'static str, &'static [u8]);

macro_rules! drawing {
    ($name:literal) => {
        ($name, include_bytes!(concat!("../../../../assets/icons/", $name, ".svg")))
    };
}

pub fn of(icon: Icon) -> Drawing {
    match icon {
        Icon::Pin => drawing!("pin"),
        Icon::Pinned => drawing!("pinned"),
    }
}

/// ファイルの種類の絵と、その色。名前から分からないものには、色を付けない。
pub fn of_file(kind: FileKind) -> (Drawing, Option<Face>) {
    let (drawing, face): (Drawing, _) = match kind {
        FileKind::Code => (drawing!("files/code"), Face::Function),
        FileKind::Markup => (drawing!("files/markup"), Face::Tag),
        FileKind::Style => (drawing!("files/style"), Face::Attribute),
        FileKind::Data => (drawing!("files/data"), Face::Number),
        FileKind::Document => (drawing!("files/document"), Face::Type),
        FileKind::Shell => (drawing!("files/shell"), Face::String),
        FileKind::Image => (drawing!("files/image"), Face::Constant),
        FileKind::Archive => (drawing!("files/archive"), Face::Operator),
        FileKind::Other => return (drawing!("files/other"), None),
    };
    (drawing, Some(face))
}

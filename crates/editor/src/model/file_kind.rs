//! ファイルの名前から決まる、大まかな種類。一覧で見分けるためだけに使い、開き方は変えない。

use std::path::Path;

use crate::model::language::Language;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Code,
    Markup,
    Style,
    Data,
    Document,
    Shell,
    Image,
    Archive,
    /// 名前からは分からない。
    Other,
}

/// 中身の言葉では決まらないもの。
const EXTENSIONS: &[(FileKind, &[&str])] = &[
    (FileKind::Document, &["txt", "rst", "org", "pdf", "doc", "docx", "rtf"]),
    (FileKind::Data, &["csv", "tsv", "lock", "sqlite", "db", "xls", "xlsx"]),
    (FileKind::Image, &["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "svg", "avif", "tif", "tiff"]),
    (FileKind::Archive, &["zip", "gz", "tgz", "xz", "bz2", "zst", "7z", "rar", "tar", "jar"]),
];

impl FileKind {
    /// 足すものは `Other` より前に書く。忘れると、数が合わずコンパイルできない。
    pub const ALL: [Self; Self::Other as usize + 1] = [
        Self::Code,
        Self::Markup,
        Self::Style,
        Self::Data,
        Self::Document,
        Self::Shell,
        Self::Image,
        Self::Archive,
        Self::Other,
    ];

    pub fn of(path: &Path) -> Self {
        match Language::of_path(path).name {
            "Text" => Self::of_extension(path).unwrap_or(Self::Other),
            // SVG は、言葉としては XML
            "XML" => Self::of_extension(path).unwrap_or(Self::Markup),
            "HTML" | "Vue" | "Svelte" => Self::Markup,
            "CSS" | "SCSS" | "Less" | "Sass" => Self::Style,
            "JSON" | "TOML" | "YAML" | "INI" | "Conf" | "Properties" | "Apache" | "Nginx" => Self::Data,
            "Markdown" | "AsciiDoc" | "LaTeX" | "Diff" => Self::Document,
            "Shell" | "PowerShell" | "Batch" => Self::Shell,
            _ => Self::Code,
        }
    }

    fn of_extension(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_string_lossy().to_ascii_lowercase();
        Some(EXTENSIONS.iter().find(|(_, all)| all.contains(&&*extension))?.0)
    }
}

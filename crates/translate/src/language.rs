//! 訳先の言語。

use constants::translate::JAPANESE_PERCENT;

#[derive(Debug, PartialEq, Eq)]
pub struct Language {
    pub code: &'static str,
    pub name: &'static str,
}

const fn language(code: &'static str, name: &'static str) -> Language {
    Language { code, name }
}

const JAPANESE: Language = language("ja", "Japanese");
const ENGLISH: Language = language("en", "English");

/// よく使うものを先に、残りは符号の順。
pub static LANGUAGES: &[Language] = &[
    JAPANESE,
    language("ja-easy", "Easy Japanese"),
    ENGLISH,
    language("zh-hans", "Chinese (Simplified)"),
    language("zh-hant", "Chinese (Traditional)"),
    language("ko", "Korean"),
    language("ar", "Arabic"),
    language("az", "Azerbaijani"),
    language("be", "Belarusian"),
    language("bg", "Bulgarian"),
    language("bn", "Bengali"),
    language("ca", "Catalan"),
    language("ceb", "Cebuano"),
    language("de", "German"),
    language("es", "Spanish"),
    language("et", "Estonian"),
    language("eu", "Basque"),
    language("fa", "Persian"),
    language("fr", "French"),
    language("gu", "Gujarati"),
    language("he", "Hebrew"),
    language("hi", "Hindi"),
    language("hr", "Croatian"),
    language("hu", "Hungarian"),
    language("hy", "Armenian"),
    language("id", "Indonesian"),
    language("it", "Italian"),
    language("jv", "Javanese"),
    language("ka", "Georgian"),
    language("kk", "Kazakh"),
    language("km", "Khmer"),
    language("lt", "Lithuanian"),
    language("lv", "Latvian"),
    language("ml", "Malayalam"),
    language("mr", "Marathi"),
    language("ms", "Malay"),
    language("my", "Burmese"),
    language("ne", "Nepali"),
    language("nl", "Dutch"),
    language("pa", "Punjabi"),
    language("pl", "Polish"),
    language("ru", "Russian"),
    language("si", "Sinhala"),
    language("sk", "Slovak"),
    language("sl", "Slovenian"),
    language("sr", "Serbian"),
    language("sw", "Swahili"),
    language("ta", "Tamil"),
    language("te", "Telugu"),
    language("th", "Thai"),
    language("tl", "Tagalog"),
    language("ur", "Urdu"),
    language("uz", "Uzbek"),
    language("vi", "Vietnamese"),
];

impl Language {
    /// 符号か名前で引く。大文字と小文字は区別しない。
    pub fn find(typed: &str) -> Option<&'static Self> {
        let typed = typed.trim();
        // モデルの説明では、やさしい日本語をこう書く
        let typed = if typed.eq_ignore_ascii_case("ja(easy)") { "ja-easy" } else { typed };
        LANGUAGES.iter().find(|l| [l.code, l.name].iter().any(|known| known.eq_ignore_ascii_case(typed)))
    }

    /// 文体を選べるか。
    pub fn has_styles(&self) -> bool {
        self.code == "ja"
    }

    /// 文と文の間に空白を置くか。
    pub(crate) fn is_spaced(&self) -> bool {
        !["ja", "ja-easy", "zh-hans", "zh-hant", "th", "my", "km"].contains(&self.code)
    }
}

/// 決めなかったときの訳先。日本語の文なら英語、ほかは日本語。
pub fn default_target(text: &str) -> &'static Language {
    let is_japanese =
        |c: char| matches!(c, 'ぁ'..='ヿ' | '㐀'..='䶿' | '一'..='鿿' | '\u{f900}'..='\u{faff}' | 'ｦ'..='ﾟ');
    let (mut letters, mut japanese) = (0, 0);
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        letters += 1;
        japanese += usize::from(is_japanese(c));
    }
    if letters > 0 && japanese * 100 >= letters * JAPANESE_PERCENT { &ENGLISH } else { &JAPANESE }
}

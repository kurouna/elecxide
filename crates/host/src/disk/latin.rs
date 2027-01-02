//! 西欧の文 (windows-1252) と、短い日本語を見分ける。
//!
//! 西欧の文字は、次の文字を巻き込んで漢字や半角のカナに読める (`très` は `tr鑚`)。元のバイト列に書き戻せるので、
//! 読めたことだけでは決められない。英字との並び方が、どちらの文として自然かを見る。

/// `bytes` の中の 1 バイトと、その周り。無い所は空白とみなす。
struct Place<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Place<'_> {
    fn before(&self, n: usize) -> u8 {
        self.at.checked_sub(n).map_or(b' ', |at| self.bytes[at])
    }

    fn after(&self, n: usize) -> u8 {
        self.bytes.get(self.at + n).copied().unwrap_or(b' ')
    }

    /// 語の中の `’` か。`N値` の `値` は `’l`、`C段` の `段` は `’i` とも読めるので、後に続く語の形まで見る。
    fn is_apostrophe(&self) -> bool {
        let letter = |b: u8| b.is_ascii_alphabetic();
        let (one, two) = (self.before(1), self.before(2));
        let (next, then) = (self.after(1), self.after(2));
        let goes_on = then.is_ascii_lowercase() || is_accent(then);
        // don’t it’s we’re
        let short = [&b"t"[..], b"s", b"d", b"re", b"ve", b"ll"]
            .into_iter()
            .any(|end| self.bytes[self.at + 1..].starts_with(end) && !letter(self.after(1 + end.len())));
        let is_initial = !letter(two);
        // `Windows段v2` は `Windows’iv2`。脚注の番号は、もっと長い語に付く
        let word = self.bytes[self.at + 1..].iter().take_while(|b| letter(**b) || is_accent(**b)).count();
        let is_name = word <= 2 && self.after(1 + word).is_ascii_digit();
        // l’été d’un aujourd’hui dell’arte
        // `Windows段a`。子音と s の後では、母音を略さない
        let is_plural = matches!(one, b's' | b'S') && letter(two) && !b"aeiouyAEIOUY".contains(&two);
        // `a定a` は `a’èa`。母音を略した後 (c’è、l’été) には、略さなかった母音は残らない。qu’à の u は別
        let is_elided = !b"aeioAEIO".contains(&one);
        let is_vowel = b"aeiouhy".contains(&next) || (is_accent(next) && is_elided);
        let has_vowel = !is_name && !is_plural && is_vowel && goes_on;
        letter(one)
            && (short
                || has_vowel
                // I’m
                || (is_initial && matches!(one, b'i' | b'I') && next == b'm' && !letter(then))
                // o’clock
                || (is_initial && matches!(one, b'o' | b'O') && next == b'c' && then == b'l')
                // O’Brien l’Europe
                || (is_initial && next.is_ascii_uppercase() && goes_on)
                // il n’a pas, il n’y va pas
                || (is_initial && b"ay".contains(&next) && !letter(then)))
    }

    /// 半角のカナに読める 1 バイトが、西欧の文字か記号として自然か。`opened` は、初めの `«` の所。
    fn is_natural_sign(&self, b: u8, opened: Option<usize>) -> bool {
        let (before, next) = (self.before(1), self.after(1));
        match b {
            0xDF => true, // ß
            0xD7 => false,
            // 西欧の大文字は、小文字の後には来ない
            0xC0..=0xDE => !before.is_ascii_lowercase(),
            // ¡ ¿
            0xA1 | 0xBF => !before.is_ascii_alphanumeric() && next.is_ascii_alphabetic(),
            0xA3 => next.is_ascii_digit(), // £
            // § © « ® °
            0xA7 | 0xA9 | 0xAB | 0xAE | 0xB0 => !(before.is_ascii_alphabetic() && next.is_ascii_alphabetic()),
            0xBB => opened.is_some_and(|at| at < self.at), // »
            // ² ³
            0xB2 | 0xB3 => before == b'm' && !next.is_ascii_alphabetic(),
            // ¼ ½ ¾
            0xBC..=0xBE => before.is_ascii_digit(),
            _ => false,
        }
    }
}

/// アクセントの付いた小文字か ß。
fn is_accent(b: u8) -> bool {
    b >= 0xDF && b != 0xF7
}

/// 日本語などの 2 バイトの文字コード `name` で読めたが、西欧の文字が次の文字を巻き込んだだけか。
///
/// 半角でない所のすべてが、西欧の文と見て自然なときだけ真。Shift_JIS のふだん使う漢字とかなは 1 バイト目が
/// 0xE0 より小さく、EUC-JP のものも 0xDF より小さいので、1 文字でもあれば偽になる。
pub(super) fn is_western(bytes: &[u8], name: &str) -> bool {
    let is_sjis = name == "shift_jis";
    let is_half_kana = |b: u8| is_sjis && (0xA1..=0xDF).contains(&b);
    let opened = bytes.iter().position(|b| *b == 0xAB);
    let (mut at, mut needs_words) = (0, false);
    while let Some(&b) = bytes.get(at) {
        let place = Place { bytes, at };
        let (before, next) = (place.before(1), place.after(1));
        let (is_natural, width) = match b {
            0..=0x7F => (true, 1),
            0x80 if is_sjis => (true, 1), // €
            0x92 if is_sjis => (place.is_apostrophe(), 2),
            // 半角のカナは続けて書く
            _ if is_half_kana(b) => {
                (!is_half_kana(before) && !is_half_kana(next) && place.is_natural_sign(b, opened), 1)
            }
            _ if next.is_ascii_lowercase() => (is_accent(b), 2),
            // EUC-JP では、2 つ続けば読める。英単語の中に、漢字は来ない
            _ => {
                let is_word = before.is_ascii_alphabetic() && place.after(2).is_ascii_alphabetic();
                (is_accent(b) && is_accent(next) && (is_sjis || is_word), 2)
            }
        };
        if !is_natural {
            return false;
        }
        needs_words |= b >= 0xC0;
        at += width;
    }
    // 漢字 1 文字だけのファイルに、西欧の言葉らしい所は無い
    !needs_words || bytes.windows(2).any(|pair| pair.iter().all(u8::is_ascii_alphabetic))
}

/// EUC-JP の、ふだん使う漢字とかなだけか。西欧の文と見ると、英単語に大文字や記号が付いてしまうときだけ真。
pub(super) fn is_euc_japanese(bytes: &[u8], name: &str) -> bool {
    let (mut at, mut is_odd) = (0, false);
    while let Some(&b) = bytes.get(at) {
        let place = Place { bytes, at };
        at += match b {
            0..=0x7F => 1,
            // 半角のカナ
            0x8E => {
                is_odd = true;
                2
            }
            0xA1..=0xA5 | 0xB0..=0xCF => {
                let is_capital = place.after(1) < 0xDF;
                is_odd |= place.before(1).is_ascii_lowercase()
                    || (b < 0xC0 && place.before(1).is_ascii_alphabetic())
                    || (!is_capital && place.after(2).is_ascii_uppercase());
                2
            }
            _ => return false,
        };
    }
    is_odd && name == "euc-jp"
}

use std::io::{self, Read};
use std::ops::ControlFlow;

use host::process::lines::{Latest, Lines, TooLong};
use host::process::read_some;
use proptest::prelude::*;

/// `parts` に分けて届いた行。
fn read<'a>(limit: usize, parts: impl IntoIterator<Item = &'a [u8]>) -> Result<Vec<String>, TooLong> {
    let (mut lines, mut all) = (Lines::new(limit), Vec::new());
    for part in parts {
        lines.take(part, |line| {
            all.push(line.to_owned());
            ControlFlow::Continue(())
        })?;
    }
    Ok(all)
}

#[test]
fn a_line_longer_than_the_limit_is_refused_however_it_ends() {
    assert_eq!(read(4, [&b"1234\n1234\r"[..]]), Err(TooLong), "`\\r` も数える");
    assert_eq!(read(4, [&b"1234\n12"[..], b"34\n"]), Ok(vec!["1234".into(), "1234".into()]));
    for parts in [&[&b"12345\n"[..]][..], &[b"12345"], &[b"1234", b"5\n"], &[b"1\n1234", b"5"]] {
        assert_eq!(read(4, parts.iter().copied()), Err(TooLong), "{parts:?}");
    }
}

#[test]
fn nothing_is_read_after_a_break() {
    let (mut lines, mut all) = (Lines::new(100), Vec::new());
    let read = lines.take(b"a\nstop\nb\n", |line| {
        all.push(line.to_owned());
        if line == "stop" { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    });
    assert_eq!((read, all), (Ok(()), vec!["a".to_owned(), "stop".into()]));
}

#[test]
fn only_the_end_of_the_errors_is_kept() {
    let mut errors = Latest::new(10);
    assert_eq!(errors.text("utf-8"), "");
    errors.take(b" one\r\n");
    assert_eq!(errors.text("utf-8"), "one");
    errors.take("二\n三\n".as_bytes());
    assert_eq!(errors.text("utf-8"), "二\n三", "切れた行は見せない");
    errors.take(&"あ".repeat(100).into_bytes());
    assert_eq!(errors.text("utf-8"), "あああ", "1 行だけなら、文字の切れ目から");
    // 日本語の Windows の `cmd.exe` は、見つからないことを Shift_JIS で言う
    let mut errors = Latest::new(100);
    errors.take(b"'x' \x82\xcd\x81A\r\n");
    assert_eq!(errors.text("shift_jis"), "'x' は、");
}

/// 合図に割り込まれただけでは、流れは終わらない。
#[test]
fn an_interrupted_read_goes_on() {
    struct Interrupted(Vec<io::Result<&'static [u8]>>);
    impl Read for Interrupted {
        fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
            let part = self.0.remove(0)?;
            bytes[..part.len()].copy_from_slice(part);
            Ok(part.len())
        }
    }
    let interrupted = || Err(io::ErrorKind::Interrupted.into());
    let broken = Err(io::ErrorKind::BrokenPipe.into());
    let mut pipe = Interrupted(vec![interrupted(), interrupted(), Ok(b"ab"), Ok(b""), broken]);
    let mut bytes = [0; 8];
    assert_eq!([(); 3].map(|()| read_some(&mut pipe, &mut bytes)), [Some(2), None, None]);
}

proptest! {
    /// 文字や `\r\n` の途中で切れて届いても、まとめて届いたのと同じ行になる。
    #[test]
    fn how_it_is_cut_does_not_matter(lines in prop::collection::vec("[a-c日本😀 ]{0,6}\r?\n", 0..8), size in 1usize..9) {
        let whole = lines.concat().into_bytes();
        let wanted: Vec<_> = lines.iter().map(|line| line.trim_end_matches(['\r', '\n']).to_owned()).collect();
        prop_assert_eq!(read(1000, whole.chunks(size)), Ok(wanted));
        let (mut one, mut many) = (Latest::new(12), Latest::new(12));
        one.take(&whole);
        whole.chunks(size).for_each(|part| many.take(part));
        prop_assert_eq!(one.text("utf-8"), many.text("utf-8"));
        let is_broken = one.text("utf-8").contains(char::REPLACEMENT_CHARACTER);
        prop_assert!(!is_broken);
    }
}

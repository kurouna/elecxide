//! 元: elecxzy `electron/main/translate/loopback.test.ts`。

use plamo::{Origin, Refusal};
use proptest::prelude::*;

fn addresses(url: &str) -> Result<Vec<String>, Refusal> {
    Origin::parse(url).map(|o| o.addresses.iter().map(ToString::to_string).collect())
}

#[test]
fn only_this_pc_is_used() {
    for (url, expected) in [
        ("http://127.0.0.1:8210", &["127.0.0.1:8210"][..]),
        ("http://127.1.2.3:1/", &["127.1.2.3:1"]),
        (" HTTP://LocalHost:8080/v1/ ", &["127.0.0.1:8080", "[::1]:8080"]),
        ("http://[::1]:9000?x", &["[::1]:9000"]),
        ("http://127.0.0.1", &["127.0.0.1:80"]),
    ] {
        assert_eq!(
            addresses(url).as_deref(),
            Ok(&*expected.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
        );
    }
    for url in [
        "http://192.168.1.20:8080",
        "http://example.com",
        "http://127.0.0.256",
        "http://128.0.0.1",
        "http://localhost.example.com",
        "http://[::2]",
        "http://0.0.0.0",
        "http://[::ffff:192.168.1.20]:80",
        "http://evil.example\\@127.0.0.1",
    ] {
        assert_eq!(addresses(url), Err(Refusal::NotLocal), "{url}");
    }
}

#[test]
fn what_cannot_be_used_is_refused() {
    for url in [
        "",
        "   ",
        "not a url",
        "file:///C:/x",
        "ftp://127.0.0.1",
        "https://127.0.0.1:1",
        "http://",
        "http://:80",
        "http://u:p@127.0.0.1:1",
        "http://localhost@evil.example:80",
        "http://127.0.0.1:0",
        "http://127.0.0.1:99999",
        "http://127.0.0.1:+80",
        "http://[::1]x:80",
        "http://127.0.0.1\r\nX: y",
    ] {
        assert!(matches!(addresses(url), Err(Refusal::Invalid(_))), "{url:?}: {:?}", addresses(url));
    }
}

#[test]
fn the_host_is_named_with_its_port() {
    assert_eq!(Origin::parse("http://LOCALHOST").expect("origin").host, "localhost:80");
    assert_eq!(Origin::own(8210), Origin::parse("http://127.0.0.1:8210").expect("origin"));
}

proptest! {
    #[test]
    fn whatever_is_written_never_leaves_this_pc(
        url in "(http://)?(localhost|127\\.0\\.0\\.1|10\\.0\\.0\\.1|a|\\[::1\\]|[@:/\\\\.0-9#?\\[\\]\r ]){0,6}",
    ) {
        if let Ok(origin) = Origin::parse(&url) {
            prop_assert!(!origin.addresses.is_empty());
            prop_assert!(origin.addresses.iter().all(|a| a.ip().is_loopback()));
            prop_assert!(!origin.host.contains(char::is_whitespace));
        }
    }
}

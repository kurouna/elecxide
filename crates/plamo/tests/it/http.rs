use plamo::Origin;
use plamo::http::{Broken, Request, Response};
use proptest::prelude::*;

use crate::{cut, cuts};

fn read(parts: &[&[u8]]) -> Result<(u16, String), Broken> {
    let (mut response, mut body) = (Response::default(), Vec::new());
    for part in parts {
        body.extend(response.take(part)?);
    }
    response.close()?;
    Ok((response.status().ok_or(Broken)?, String::from_utf8_lossy(&body).into_owned()))
}

fn answer(status: u16, body: &str) -> Result<(u16, String), Broken> {
    Ok((status, body.to_owned()))
}

#[test]
fn a_request_is_written_whole() {
    let origin = Origin::own(8210);
    let get = Request { path: "/health", body: None };
    let expected = "GET /health HTTP/1.1\r\nHost: 127.0.0.1:8210\r\nConnection: close\r\n\r\n";
    assert_eq!(String::from_utf8_lossy(&get.to_bytes(&origin, None)), expected);

    let post = Request { path: "/tokenize", body: Some("\"あ\"".into()) };
    let expected = "POST /tokenize HTTP/1.1\r\nHost: 127.0.0.1:8210\r\nConnection: close\r\n\
        Authorization: Bearer k\r\nContent-Type: application/json\r\nContent-Length: 5\r\n\r\n\"あ\"";
    assert_eq!(String::from_utf8_lossy(&post.to_bytes(&origin, Some("k"))), expected);
}

#[test]
fn a_body_has_a_size_or_comes_in_chunks_or_ends_with_the_connection() {
    let sized = b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\nhelloEXTRA";
    assert_eq!(read(&[sized]), answer(200, "hello"));
    let chunked =
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nhel\r\n2;x=y\r\nlo\r\n0\r\nA: b\r\n\r\n";
    assert_eq!(read(&[chunked]), answer(200, "hello"));
    assert_eq!(read(&[b"HTTP/1.0 404 Not Found\r\n\r\nhello"]), answer(404, "hello"));
    assert_eq!(read(&[b"HTTP/1.1 204 No Content\r\n\r\n"]), answer(204, ""));
    assert_eq!(read(&[b"HTTP/1.1 200\r\nContent-Length: 0\r\n\r\n"]), answer(200, ""));
}

#[test]
fn a_notice_before_the_answer_is_skipped() {
    let bytes = b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";
    assert_eq!(read(&[bytes]), answer(200, "ok"));
}

#[test]
fn an_answer_that_is_done_needs_no_close() {
    let mut response = Response::default();
    assert_eq!(response.take(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\no"), Ok(b"o".to_vec()));
    assert!(!response.is_done());
    assert_eq!(response.take(b"k"), Ok(b"k".to_vec()));
    assert!(response.is_done());
}

#[test]
fn half_an_answer_is_not_an_answer() {
    for bytes in [
        &b""[..],
        b"HTTP/1.1 200 OK\r\n",
        b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhell",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhell",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n",
    ] {
        assert_eq!(read(&[bytes]), Err(Broken), "{:?}", String::from_utf8_lossy(bytes));
    }
}

#[test]
fn what_is_not_http_is_refused() {
    for bytes in [
        &b"SSH-2.0-OpenSSH\r\n\r\n"[..],
        b"HTTP/1.1 abc\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nno colon\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nContent-Length: -1\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip\r\n\r\nab",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n-1\r\n",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffff\r\n",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\nabc\r\n",
    ] {
        assert_eq!(read(&[bytes]), Err(Broken), "{:?}", String::from_utf8_lossy(bytes));
    }
}

#[test]
fn an_endless_answer_is_given_up() {
    let mut response = Response::default();
    assert_eq!(response.take(&vec![b'a'; 100 * 1024]), Err(Broken));
    let mut response = Response::default();
    response.take(b"HTTP/1.1 200 OK\r\n\r\n").expect("head");
    let part = vec![b'a'; 1024 * 1024];
    assert!((0..40).any(|_| response.take(&part).is_err()));
}

proptest! {
    #[test]
    fn it_reads_the_same_however_it_is_cut(
        body in "[a-z\r\n:]{0,40}",
        sizes in prop::collection::vec(1..9usize, 1..8),
        cuts in cuts(),
        is_chunked: bool,
    ) {
        let mut bytes = b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\n".to_vec();
        if is_chunked {
            bytes.extend(b"Transfer-Encoding: chunked\r\n\r\n");
            let (mut rest, mut sizes) = (body.as_bytes(), sizes.iter().cycle());
            while !rest.is_empty() {
                let (now, after) = rest.split_at(rest.len().min(*sizes.next().expect("size")));
                bytes.extend(format!("{:x}\r\n", now.len()).bytes().chain(now.iter().copied()).chain(*b"\r\n"));
                rest = after;
            }
            bytes.extend(b"0\r\n\r\n");
        } else {
            bytes.extend(format!("Content-Length: {}\r\n\r\n{body}", body.len()).bytes());
        }
        prop_assert_eq!(read(&cut(&bytes, &cuts)), answer(200, &body));
    }

    #[test]
    fn noise_never_breaks_it(parts in prop::collection::vec("(HTTP/1.1 200 OK|\r\n|Transfer-Encoding: chunked|Content-Length: 3|[0-9a-f;: ]){0,8}", 0..8)) {
        let mut response = Response::default();
        for part in &parts {
            if response.take(part.as_bytes()).is_err() {
                break;
            }
        }
        _ = response.close();
    }
}

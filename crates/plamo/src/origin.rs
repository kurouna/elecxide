//! この PC の中のサーバーの場所。
//!
//! 名前は引かない。引いた先がどこになるかは、使う人の環境で変わる。

use core::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    /// `Host` に書く名前。
    pub host: String,
    /// つないでみる順。
    pub addresses: Vec<SocketAddr>,
}

/// 使えない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotLocal,
    /// 読めないか、使えない書き方。その理由。
    Invalid(&'static str),
}

impl Origin {
    /// `http://127.0.0.1:8080/…` の形を読む。場所の後ろは使わない。
    pub fn parse(url: &str) -> Result<Self, Refusal> {
        let url = url.trim();
        let (scheme, rest) = url.split_once("://").ok_or(Refusal::Invalid("not a URL"))?;
        if scheme.eq_ignore_ascii_case("https") {
            return Err(Refusal::Invalid("https is not supported"));
        }
        if !scheme.eq_ignore_ascii_case("http") {
            return Err(Refusal::Invalid("not an http address"));
        }
        // `\` を `/` と読むものもある。どちらで読んでも同じになる所までしか見ない
        let authority = rest.split(['/', '\\', '?', '#']).next().unwrap_or_default();
        if authority.contains('@') {
            return Err(Refusal::Invalid("a name and password are not supported"));
        }
        if authority.contains(|c: char| c.is_whitespace() || c.is_control()) {
            return Err(Refusal::Invalid("not a URL"));
        }
        let after_host = if authority.starts_with('[') { authority.find(']').map(|i| i + 1) } else { None };
        let (host, port) = authority.split_at(match after_host {
            Some(end) => end,
            None => authority.find(':').unwrap_or(authority.len()),
        });
        let port = match port.strip_prefix(':') {
            None if port.is_empty() => 80,
            Some("") => 80,
            Some(digits) if digits.bytes().all(|b| b.is_ascii_digit()) => {
                digits.parse().ok().filter(|p| *p > 0).ok_or(Refusal::Invalid("not a port number"))?
            }
            _ => return Err(Refusal::Invalid("not a port number")),
        };
        if host.is_empty() {
            return Err(Refusal::Invalid("not a URL"));
        }
        let addresses = loopback(host).ok_or(Refusal::NotLocal)?;
        let addresses = addresses.into_iter().map(|ip| SocketAddr::new(ip, port)).collect();
        Ok(Self { host: format!("{}:{port}", host.to_ascii_lowercase()), addresses })
    }

    /// 自分で起こしたサーバー。
    pub fn own(port: u16) -> Self {
        Self {
            host: format!("{}:{port}", Ipv4Addr::LOCALHOST),
            addresses: vec![(Ipv4Addr::LOCALHOST, port).into()],
        }
    }
}

fn loopback(host: &str) -> Option<Vec<IpAddr>> {
    if host.eq_ignore_ascii_case("localhost") {
        return Some(vec![Ipv4Addr::LOCALHOST.into(), Ipv6Addr::LOCALHOST.into()]);
    }
    let ip: IpAddr = match host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        Some(v6) => v6.parse::<Ipv6Addr>().ok()?.into(),
        None => host.parse::<Ipv4Addr>().ok()?.into(),
    };
    ip.is_loopback().then(|| vec![ip])
}

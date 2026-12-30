//! この PC の中のサーバーと、1 つの接続で 1 度だけやり取りする。

use std::io::Write;
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use constants::process::READ_CHUNK;

use crate::process::read_some;

/// 届いたもの。
pub(super) enum Got {
    Bytes(Vec<u8>),
    /// 相手が閉じた。
    Closed,
    /// つながらなかった。
    Refused,
}

/// 尋ねている途中のもの。手放すと、接続を切る。
pub(super) struct Call(Arc<Mutex<Line>>);

#[derive(Default)]
struct Line {
    is_over: bool,
    stream: Option<TcpStream>,
}

impl Call {
    /// `addresses` を順に試し、つながったものに `bytes` を送る。届いたものは `got` に渡す。
    pub fn new(
        addresses: Vec<SocketAddr>,
        bytes: Vec<u8>,
        patience: Duration,
        got: impl Fn(Got) + Send + 'static,
    ) -> Self {
        let line = Arc::new(Mutex::new(Line::default()));
        let shared = line.clone();
        thread::spawn(move || {
            // 設定に何が書いてあっても、外へは出ない
            let mut inside = addresses.iter().filter(|address| address.ip().is_loopback());
            let connected = inside.find_map(|address| TcpStream::connect_timeout(address, patience).ok());
            let Some(mut stream) = connected else { return got(Got::Refused) };
            {
                let mut line = shared.lock().unwrap_or_else(PoisonError::into_inner);
                let Ok(copy) = stream.try_clone() else { return got(Got::Refused) };
                if line.is_over {
                    return;
                }
                line.stream = Some(copy);
            }
            // 送り終える前に断られても、その理由は読める
            _ = stream.write_all(&bytes);
            let mut chunk = vec![0; READ_CHUNK];
            while let Some(len) = read_some(&mut stream, &mut chunk) {
                got(Got::Bytes(chunk[..len].to_vec()));
            }
            got(Got::Closed);
        });
        Self(line)
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        let mut line = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        line.is_over = true;
        if let Some(stream) = line.stream.take() {
            // もう切れていれば、することが無い
            _ = stream.shutdown(Shutdown::Both);
        }
    }
}

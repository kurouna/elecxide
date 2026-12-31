//! ポートを聞いているのが誰かを書いたものを読む。OS に尋ねるのは、それぞれの OS の部品。

/// Linux の `/proc/net/tcp` から、`port` を聞いている口の番号。
pub fn of_proc(table: &str, port: u16) -> Vec<u64> {
    /// 聞いている、という状態。
    const LISTEN: &str = "0A";
    let socket = |line: &str| {
        let fields: Vec<_> = line.split_whitespace().collect();
        let (address, state, inode) = (fields.get(1)?, *fields.get(3)?, fields.get(9)?);
        let (_, at) = address.rsplit_once(':')?;
        let is_there = state == LISTEN && u16::from_str_radix(at, 16) == Ok(port);
        is_there.then(|| inode.parse().ok())?
    };
    table.lines().filter_map(socket).collect()
}

/// `lsof -Fp` の答えから、プロセスの番号。
pub fn of_lsof(answer: &str) -> Vec<u32> {
    answer.lines().filter_map(|line| line.strip_prefix('p')?.parse().ok()).collect()
}

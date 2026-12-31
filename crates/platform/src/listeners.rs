//! ポートを聞いているのが誰かを書いたものを読む。OS に尋ねるのは、それぞれの OS の部品。
//!
//! どれも、そのポートの行に読めないものがあれば `None`。読めない行を飛ばすと、ほかにも聞いているものがいることを見落とす。

/// 聞いているものがいて、すべて `is_own` か。
pub fn are_all<T>(listeners: Option<Vec<T>>, is_own: impl FnMut(&T) -> bool) -> bool {
    listeners.is_some_and(|all| !all.is_empty() && all.iter().all(is_own))
}

/// Linux の `/proc/net/tcp` から、`port` を聞いている口の番号。
pub fn of_proc(table: &str, port: u16) -> Option<Vec<u64>> {
    /// 聞いている、という状態。
    const LISTEN: &str = "0A";
    let socket = |line: &str| {
        let fields: Vec<_> = line.split_whitespace().collect();
        let (_, at) = fields.get(1)?.rsplit_once(':')?;
        let is_there = *fields.get(3)? == LISTEN && u16::from_str_radix(at, 16) == Ok(port);
        is_there.then(|| fields.get(9)?.parse().ok())
    };
    table.lines().filter_map(socket).collect()
}

/// macOS の `lsof -Fp` の答えから、プロセスの番号。
pub fn of_lsof(answer: &str) -> Option<Vec<u32>> {
    answer.lines().filter_map(|line| line.strip_prefix('p')).map(|id| id.parse().ok()).collect()
}

/// Windows の `MIB_TCPTABLE_OWNER_PID` から、`port` を聞いているプロセスの番号。
///
/// 行の数の後に、行が並ぶ。どの欄も 4 バイトで、状態、番地、ポート、相手の番地、相手のポート、プロセスの順。
pub fn of_tcp_table(table: &[u32], port: u16) -> Option<Vec<u32>> {
    let (count, rows) = table.split_first()?;
    let (rows, _) = rows.as_chunks::<6>();
    let rows = rows.get(..*count as usize)?;
    Some(rows.iter().filter(|row| u16::from_be(row[2] as u16) == port).map(|row| row[5]).collect())
}

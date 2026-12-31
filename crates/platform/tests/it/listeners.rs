//! ポートを聞いているのが誰か。それぞれの OS の答えの読み方は、その OS でなくても確かめる。

use platform::listeners::{are_all, of_lsof, of_proc, of_tcp_table};

#[test]
fn only_what_listens_on_the_port_is_found() {
    let table = "\
  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 31337 1 0 100
   1: 0100007F:1F90 0100007F:C350 01 00000000:00000000 00:00000000 00000000  1000        0 31338 1 0 100
   2: 00000000:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 42 1 0 100
   3: 0100007F:1F91 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 7 1 0 100
   4: broken
";
    assert_eq!(of_proc(table, 0x1F90), Some(vec![31337, 42]));
    assert_eq!(of_proc(table, 0x1F91), Some(vec![7]));
    assert_eq!((of_proc(table, 80), of_proc("", 80)), (Some(vec![]), Some(vec![])));
}

#[test]
fn processes_are_found_among_the_other_fields() {
    assert_eq!(of_lsof("p123\nf5\np9\n"), Some(vec![123, 9]));
    assert_eq!(of_lsof(""), Some(vec![]));
}

/// 読めない行を飛ばすと、一緒に聞いているものがいることを見落とす。
#[test]
fn what_cannot_be_read_is_not_taken_for_nothing() {
    let row =
        |port: &str, inode: &str| format!("0: 0100007F:{port} 00000000:0000 0A 0:0 0:0 0 1000 0 {inode}\n");
    assert_eq!(of_proc(&(row("0050", "1") + &row("0050", "x")), 80), None);
    assert_eq!(of_proc("0: 0100007F:0050 00000000:0000 0A", 80), None);
    assert_eq!(of_proc(&(row("0050", "1") + &row("0051", "x")), 80), Some(vec![1]), "ほかのポート");
    assert_eq!(of_lsof("p1\npx\n"), None);
    assert!(!are_all(None::<Vec<u32>>, |_| true) && !are_all(Some(Vec::<u32>::new()), |_| true));
    assert!(are_all(Some(vec![1, 1]), |id| *id == 1) && !are_all(Some(vec![1, 2]), |id| *id == 1));
}

/// 行の数だけ読む。数より行が少なければ、足りない分に何があったか分からない。
#[test]
fn a_table_is_read_as_far_as_it_says() {
    let row = |port: u16, id| [2, 0, u32::from(port.to_be()), 0, 0, id];
    let rows = [row(80, 7), row(81, 8), row(80, 9)].concat();
    let table = |count: u32| [vec![count], rows.clone()].concat();
    assert_eq!(of_tcp_table(&table(3), 80), Some(vec![7, 9]));
    assert_eq!(of_tcp_table(&table(2), 80), Some(vec![7]), "後ろは、使われていない場所");
    assert_eq!((of_tcp_table(&table(0), 80), of_tcp_table(&table(3), 82)), (Some(vec![]), Some(vec![])));
    assert_eq!((of_tcp_table(&table(4), 80), of_tcp_table(&[], 80)), (None, None));
}

/// ポートを聞いているのが誰かは、OS が知っている。
#[test]
fn the_owner_of_a_port_is_known() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let port = listener.local_addr().expect("address").port();
    let me = std::process::id();
    assert!(platform::is_heard_only_by(port, me));
    assert!(!platform::is_heard_only_by(port, me + 1), "ほかのプロセスのもの");
    drop(listener);
    assert!(!platform::is_heard_only_by(port, me), "もう誰も聞いていない");
}

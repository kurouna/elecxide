//! ポートを聞いているのが誰かを書いたもの。その OS でなくても確かめる。

use platform::listeners::{of_lsof, of_proc};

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
    assert_eq!(of_proc(table, 0x1F90), [31337, 42]);
    assert_eq!(of_proc(table, 0x1F91), [7]);
    assert!(of_proc(table, 80).is_empty() && of_proc("", 80).is_empty());
}

#[test]
fn processes_are_found_among_the_other_fields() {
    assert_eq!(of_lsof("p123\nf5\np9\n"), [123, 9]);
    assert!(of_lsof("").is_empty() && of_lsof("px\nf1\n").is_empty());
}

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use plugin::Brake;

#[test]
fn pulling_is_seen_through_every_copy_and_rings_each_time() {
    let brake = Brake::default();
    brake.pull();
    let brake = Brake::default();
    let rung = Arc::new(AtomicUsize::new(0));
    let count = rung.clone();
    brake.on_pull(move || _ = count.fetch_add(1, SeqCst));
    let copy = brake.clone();
    assert!(!copy.is_pulled());
    brake.pull();
    brake.pull();
    assert!(copy.is_pulled());
    assert_eq!(rung.load(SeqCst), 2);
}

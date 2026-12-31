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

/// 動かし始める前に引かれていたら、始めるとすぐに止まる。
#[test]
fn a_brake_pulled_before_the_start_rings_at_once() {
    let brake = Brake::default();
    brake.pull();
    let rung = Arc::new(AtomicUsize::new(0));
    let count = rung.clone();
    brake.on_pull(move || _ = count.fetch_add(1, SeqCst));
    assert_eq!(rung.load(SeqCst), 1);
}

/// 続けて別のものを動かしたら、新しい方を止める。
#[test]
fn the_last_bell_is_rung() {
    let brake = Brake::default();
    let rung = [0; 2].map(|_| Arc::new(AtomicUsize::new(0)));
    for count in rung.clone() {
        brake.on_pull(move || _ = count.fetch_add(1, SeqCst));
    }
    brake.pull();
    assert_eq!(rung.map(|count| count.load(SeqCst)), [0, 1]);
}

/// 鳴らされる側が、同じブレーキに触っても固まらない。
#[test]
fn a_bell_may_touch_its_brake() {
    let (brake, (said, heard)) = (Brake::default(), std::sync::mpsc::channel());
    let own = brake.clone();
    std::thread::spawn(move || {
        let (again, inner) = (own.clone(), said.clone());
        own.on_pull(move || {
            again.on_pull(|| {});
            _ = inner.send(again.is_pulled());
        });
        own.pull();
    });
    assert_eq!(heard.recv_timeout(std::time::Duration::from_secs(10)), Ok(true));
}

/// 入れ替えられて手放されるものが、同じブレーキに触っても固まらない。
#[test]
fn a_replaced_bell_may_touch_its_brake_as_it_goes() {
    struct Farewell(Brake, std::sync::mpsc::Sender<()>);
    impl Drop for Farewell {
        fn drop(&mut self) {
            self.0.pull();
            _ = self.1.send(());
        }
    }
    let (brake, (said, heard)) = (Brake::default(), std::sync::mpsc::channel());
    std::thread::spawn(move || {
        let farewell = Farewell(brake.clone(), said);
        brake.on_pull(move || _ = &farewell);
        brake.on_pull(|| {});
    });
    assert_eq!(heard.recv_timeout(std::time::Duration::from_secs(10)), Ok(()));
}

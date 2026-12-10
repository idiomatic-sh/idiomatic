use super::collector;
use std::hint::black_box;
use std::time::Duration;

#[test]
fn a_busy_interval_accumulates_wall_and_thread_cpu_time() {
    let start = collector::start();
    let mut checksum = 0_u64;
    for value in 0..100_000 {
        checksum = black_box(checksum.rotate_left(7) ^ value);
    }
    assert_ne!(checksum, 0);
    let elapsed = collector::elapsed(&start);
    assert!(elapsed.wall > Duration::ZERO);
    assert!(elapsed.cpu > Duration::ZERO);
}

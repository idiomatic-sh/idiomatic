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

#[test]
fn a_lending_replay_requires_exactly_one_dispatch_and_prices_its_body() {
    use instrumentation::Instruments as _;
    let recorder = crate::RecordingKit::default();
    let kit = recorder.component();
    recorder.begin_sample();
    let parse = kit.enter("parse".into());
    kit.leave(parse, &[]);
    assert!(
        recorder.observations().is_err(),
        "a parse cannot stand in for a fill"
    );

    kit.measure("fill".into(), || {
        let nested = kit.enter("nested".into());
        kit.leave(nested, &[]);
    });
    let decoded = kit.enter("decode".into());
    kit.leave(decoded, &[]);
    let one = recorder.observations().expect("one completed operation");
    assert_eq!(one.points.len(), 2);
    let fill = one
        .points
        .iter()
        .find(|(point, _)| point.0.as_ref() == "fill")
        .expect("the actual component was recorded")
        .1;
    let elapsed = one
        .component_elapsed
        .expect("the call supplies its own clocks");
    assert_eq!(elapsed.wall, fill.wall);
    assert_eq!(elapsed.cpu, fill.cpu);
    kit.measure("second".into(), || ());
    assert!(
        recorder.observations().is_err(),
        "a parent running two fills cannot act as an independent replay"
    );
}

#[test]
fn a_native_conformance_target_preserves_its_default_and_accepts_replay_options() {
    assert!(!crate::selected_from_args(["--nocapture"]));
    assert!(crate::selected_from_args(["--case", "leaf"]));
    assert!(crate::selected_from_args(["--bmf"]));
}

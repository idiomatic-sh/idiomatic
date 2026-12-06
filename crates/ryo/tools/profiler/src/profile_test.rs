//! Exercise actual return values, worker attribution and invalid recordings at composition.
use super::profile;
use instrumentation::{Instruments, MeasurementCount, Off, point_literal};

fn scan<I>(kit: &I, corpus: &[u8]) -> Vec<usize>
where
    I: Instruments,
{
    let point = point_literal(b"test.newlines");
    let start = kit.enter(point);
    let positions: Vec<_> = corpus
        .iter()
        .enumerate()
        .filter_map(|(index, byte)| (*byte == b'\n').then_some(index))
        .collect();
    kit.leave(
        start,
        &[MeasurementCount {
            name: "matches".into(),
            value: u64::try_from(positions.len())
                .expect("test positions fit")
                .into(),
        }],
    );
    positions
}

#[test]
fn preserves_application_output_and_each_workers_count() {
    let input = b"first\nsecond\n";
    let expected = scan(&Off, input);
    let measured = profile(|kit| {
        std::thread::scope(|scope| {
            let worker = scope.spawn(|| scan(kit, input));
            let local = scan(kit, input);
            assert_eq!(worker.join().expect("worker completed"), local);
            local
        })
    })
    .expect("both workers closed their spans");
    assert_eq!(measured.output, expected);
    assert_eq!(measured.output, [5, 12]);
    assert_eq!(measured.observations.threads.len(), 2);
    assert!(
        measured
            .observations
            .threads
            .values()
            .all(|worker| worker.points["test.newlines"].counts["matches"] == 2)
    );
}

#[test]
fn reports_an_unfinished_span() {
    use instrumentation::recording::RecordingError;
    let observed = profile(|kit| drop(kit.enter(point_literal(b"test.open"))));
    assert!(matches!(observed, Err(RecordingError::OpenSpans)));
}

//! The historical two files with three Defines rows, observed with a recorder and with Off.
#![cfg(test)]
use crate::test_streams;
use crate::test_streams::{node, relation};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;

const SOURCE: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/fed/counters/test.rs";
fn observed<I>(kit: I) -> ([(u64, u64); 2], Vec<usize>)
where
    I: Instruments,
{
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let mut dictionary = fixture_words.layer(&FrozenDictionary::default());
    let [kind, first, second, name_a, name_b, _never] =
        ["kind", "r1", "r2", "a", "b", "zzz"].map(|word| {
            u64::from(u32::from(
                fixture_words.intern(&mut dictionary, word.as_bytes().into()),
            ))
        });
    let physical = [
        [0, kind, first, name_a, 0, 0, 0],
        [1, kind, second, name_b, 1, 0, 0],
        [2, kind, first, name_a, 2, 0, 0],
    ];
    let calls = [
        (test_streams::equals("name", "a"), vec![relation()]),
        (test_streams::project(&["name"]), vec![node(0)]),
        (crate::run::service_test::all_selected(), vec![node(1)]),
        (test_streams::equals("name", "zzz"), vec![node(0)]),
    ];
    let mut w = test_streams::with_definitions(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        &physical,
        kit,
        dictionary,
    )
    .unwrap();
    let mut delivered = Vec::new();
    let mut per_file = [(0, 0); 2];
    for (file, total) in per_file.iter_mut().enumerate() {
        w.input.file = u64::try_from(file).unwrap().into();
        for ordinal in [0, 1, 2, 3] {
            delivered.push(test_streams::output(&mut w, ordinal).unwrap().len());
        }
        let observed = w.worker.counts();
        *total = (
            u64::from(observed.step_runs),
            u64::from(observed.nodes_made),
        );
        w.worker.ended();
    }
    (per_file, delivered)
}
#[test]
fn succeeds() {
    let recorder = Recorder::default();
    let observed_on = observed(recorder.clone());
    assert_eq!(observed_on.1, [2, 1, 1, 0, 2, 1, 1, 0]);
    let snapshot = recorder.snapshot().unwrap();
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let project = &points["operators.kernel.project"];
    let select = &points["operators.kernel.select"];
    assert_eq!(
        (
            project.calls,
            project.counts["rows_in"],
            project.counts["rows_out"]
        ),
        (2, 4, 2)
    );
    crate::cases::check(
        SOURCE,
        "counters_sum_each_nodes_makings_and_rows_over_the_files",
        &(6, 12, 6),
        &(
            select.calls,
            select.counts["rows_in"],
            select.counts["rows_out"],
        ),
    );
    assert_eq!(observed_on.0, [(4, 4), (4, 0)]);
    let observed_off = observed(Off);
    // Off has no observation store. Both executions must deliver the same rows and do the same work.
    crate::cases::check(
        SOURCE,
        "counters_off_count_nothing",
        &observed_on,
        &observed_off,
    );
}

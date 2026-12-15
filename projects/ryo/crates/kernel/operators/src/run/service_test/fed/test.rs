//! Preserve each ordered input's contribution and the complete historical program population.
#![cfg(test)]
use crate::test_streams::node;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    operator_catalog::types::OperatorCall as Call, operator_catalog::types::UnionArguments,
    prepare::types::PlanInput, run::types::NodeRows, test_feeds, test_streams,
};
use instrumentation::recording::Recorder;

const SOURCE: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/fed/test.rs";

fn kernel_totals(recorder: &Recorder) -> (u64, u64) {
    let snapshot = recorder.snapshot().unwrap();
    snapshot
        .threads
        .get(&std::thread::current().id())
        .map_or((0, 0), |thread| {
            thread
                .points
                .iter()
                .filter(|(name, _)| name.starts_with("operators.kernel."))
                .fold((0, 0), |(reads, writes), (_, point)| {
                    (
                        reads + point.counts.get("rows_in").copied().unwrap_or_default(),
                        writes + point.counts.get("rows_out").copied().unwrap_or_default(),
                    )
                })
        })
}
#[test]
fn succeeds() {
    let mut steps = test_feeds::text_program();
    let Call::Capture(mut captured) = test_streams::capture() else {
        panic!("expected the registered operator shape")
    };
    captured.pattern = "{x}".to_owned().into();
    captured.captures = test_feeds::names(&["x"]);
    steps.extend([
        test_feeds::one(super::super::all_selected()),
        (
            super::super::all_selected(),
            vec![PlanInput::Relation(1.into())],
        ),
        (
            super::super::all_selected(),
            vec![PlanInput::Relation(2.into())],
        ),
        (
            Call::Capture(captured.clone()),
            vec![PlanInput::Relation(1.into())],
        ),
        (Call::Capture(captured), vec![node(0)]),
        (
            Call::Union(UnionArguments {
                left: 0.into(),
                right: 1.into(),
                extra: Vec::new(),
            }),
            vec![node(0), node(0)],
        ),
    ]);
    let recorder = Recorder::default();
    let mut w = test_feeds::prepared(&steps, &["alpha", "beta", "alpha"], recorder.clone());
    let mut fed = Vec::new();
    // A no-match filter on the sole reader can stop before opening its kernel (10).
    // Project is distinct in the signed worker, so nodes 4, 5, 6 and 8 receive fewer duplicate rows.
    // The seeded closure (15) reads two selected left and three closure rows.
    // Axis (16) visits both declared input tables, then refuses their missing structural columns.
    for i in 0..steps.len() {
        let before = kernel_totals(&recorder);
        let got = test_streams::output(&mut w, u32::try_from(i).unwrap());
        let after = kernel_totals(&recorder);
        fed.push(after.0 - before.0);
        match i {
            16 => assert!(
                matches!(&got,Err(crate::operator_catalog::errors::OperatorFault::NoColumnNamed(detail)) if detail.name.as_ref()=="parent")
            ),
            18 | 23 => assert!(matches!(
                got,
                Err(crate::operator_catalog::errors::OperatorFault::ShapeMismatch)
            )),
            21 => assert!(matches!(
                got,
                Err(crate::operator_catalog::errors::OperatorFault::Unbound)
            )),
            _ => {
                assert!(got.is_ok(), "unexpected refusal for node {i}: {got:?}");
            }
        }
    }
    w.worker.ended();
    assert!(matches!(w.worker.rows(35.into()), NodeRows::Absent));
    crate::cases::check(
        SOURCE,
        "fed_follows_the_logical_inputs",
        &[
            3, 3, 2, 1, 2, 3, 3, 4, 1, 5, 0, 3, 3, 3, 3, 5, 8, 4, 3, 4, 3, 3, 3, 6, 3, 3, 3, 3, 3,
            3, 3, 4, 3, 4, 2, 4,
        ]
        .as_slice(),
        &fed.as_slice(),
    );
}

/// The historical feed passes heterogeneous Defines columns to both graph calls.
/// Supply the same fixture's real edges to verify the accepted graph operations as well.
#[test]
fn named_tree_edges_execute() {
    let mut graph = test_feeds::text_program();
    graph[16].1[1] = PlanInput::Relation(2.into());
    let Call::Cycles(cycles) = &mut graph[18].0 else {
        panic!("expected the archived cycle call");
    };
    cycles.source = "parent".to_owned().into();
    cycles.destination = "child".to_owned().into();
    graph[18].1 = vec![PlanInput::Relation(2.into())];
    let mut worker = test_feeds::prepared(&graph, &["alpha", "beta", "alpha"], Recorder::default());
    let parents = test_streams::output(&mut worker, 16).unwrap();
    assert_eq!(parents.len(), 1);
    assert_eq!((parents[0][0], parents[0].last().copied()), (2, Some(0)));
    assert_eq!(test_streams::output(&mut worker, 18), Ok(Vec::new()));
}

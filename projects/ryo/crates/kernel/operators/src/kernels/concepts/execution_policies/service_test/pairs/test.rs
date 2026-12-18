//! Exercise both selections through a live kernel invocation and output publication.
use super::super::{CountingOutputs, TracePolicy};
use crate::kernels::concepts::composite_probe::types::CompositeProbeReader;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::OutputColumn;
use crate::operator_catalog::collections::operators::base::types::BaseWriter;
use crate::operator_catalog::collections::operators::ordered_match::types::{
    FileScope, Input, Pairing,
};
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::collections::operators::rows::types::RowsWriter;
use crate::operator_catalog::collections::operators::union::types::UnionWriter;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::operator_catalog::concepts::ordered_pair::interface::OrderedPairServicePort;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::service_test::ScanRecorder;
use crate::run::types::NodeTable;
use crate::run_factory;
use crate::test_tables::TestTable;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// Count completed loans on the set worker's own recorder, separately from policy selection.
fn bindings(kit: &Recorder) -> u64 {
    let snapshot = kit.snapshot().expect("all set sessions returned");
    snapshot
        .threads
        .get(&thread::current().id())
        .and_then(|thread| {
            thread
                .points
                .get("ryo_operators::kernels::concepts::ordered_sets_binding::service::bind_sets")
        })
        .map_or(0, |point| point.calls)
}

fn run(
    kind: OperatorName,
    paired: impl PairedBindingServicePort + Clone + Send + Sync,
    sets: impl OrderedSetsBindingServicePort + Clone + Send + Sync,
) -> Result<NodeTable<TestTable>, OperatorFault> {
    super::super::execute_with_bindings(
        kind,
        4,
        crate::run::concepts::native_keyed::factory::new(
            Off,
            crate::run::concepts::native_tables::factory::new(
                Off,
                crate::run::concepts::writers::factory::new(Off),
            ),
        ),
        crate::kernels::concepts::axis::factory::new(Off),
        paired,
        sets,
    )
}

#[test]
fn traversal_and_membership_use_their_own_selected_readers() {
    let traversal = Arc::new(AtomicUsize::default());
    let membership = Arc::new(AtomicUsize::default());
    let outputs = Arc::new(AtomicUsize::default());
    let frames = Arc::new(AtomicUsize::default());
    let direct = TracePolicy {
        limit: 1,
        inner: run_factory::paired_columns(Off),
        calls: Arc::clone(&traversal),
    };
    let nested = TracePolicy {
        limit: 1,
        inner: run_factory::paired_columns(Off),
        calls: Arc::clone(&membership),
    };
    let loans = Recorder::default();
    let sets = TracePolicy {
        limit: 1,
        inner: crate::kernels::concepts::ordered_sets_binding::factory::new(
            ScanRecorder {
                scope: "sets",
                events: loans.clone(),
            },
            nested,
            CountingOutputs {
                sessions: Arc::default(),
                inner: crate::run::concepts::writers::factory::new(Off),
                calls: Arc::clone(&outputs),
            },
            crate::operator_catalog::concepts::output_binding::factory::new(
                ScanRecorder {
                    scope: "sets",
                    events: loans.clone(),
                },
                BaseWriter::default(),
                RowsWriter::default(),
                UnionWriter::default(),
            ),
        ),
        calls: Arc::clone(&frames),
    };
    let walked = run(OperatorName::OrderedDfs, direct.clone(), sets.clone()).unwrap();
    assert!(matches!(walked, NodeTable::Materialized(_)));
    assert_eq!(traversal.load(Ordering::Relaxed), 1);
    assert_eq!(membership.load(Ordering::Relaxed), 0);
    assert_eq!(frames.load(Ordering::Relaxed), 0);
    assert_eq!(bindings(&loans), 0);
    assert_eq!(outputs.load(Ordering::Relaxed), 0);

    let NodeTable::Materialized(common) = run(OperatorName::Intersection, direct, sets).unwrap()
    else {
        panic!("expected shared rows")
    };
    assert_eq!(common.rows_as_words().len(), 4);
    assert_eq!(traversal.load(Ordering::Relaxed), 1);
    assert_eq!(membership.load(Ordering::Relaxed), 1);
    assert_eq!(frames.load(Ordering::Relaxed), 1);
    assert_eq!(bindings(&loans), 1);
    assert_eq!(outputs.load(Ordering::Relaxed), 1);
}

/// A caller can refuse ordered comparisons without changing either source reader.
#[derive(Clone)]
struct RefuseGroups(Off);

impl ObservationServicePort for RefuseGroups {
    type Kit = Off;
    fn operation_observer(&self) -> &Off {
        &self.0
    }
}

impl OrderedMatchGroupsServicePort for RefuseGroups {
    type Policy = Self;
    fn group_policy(&self) -> &Self {
        self
    }
    type Pair<'a, 'scan, S>
        = Self
    where
        Self: 'a,
        'scan: 'a,
        S: PairedColumnsServicePort<
                'scan,
                0,
                Right = <S as PairedColumnsServicePort<'scan, 0>>::Left,
            > + 'a;
}
impl<S> From<(&RefuseGroups, &mut S)> for RefuseGroups {
    fn from((owner, _session): (&RefuseGroups, &mut S)) -> Self {
        owner.clone()
    }
}
impl OrderedPairServicePort for RefuseGroups {
    fn pair_rows(
        &mut self,
        _left: &Input<'_>,
        _right: &Input<'_>,
        _output: &[OutputColumn],
        pairing: Pairing<'_>,
        _excluded: FileScope<'_>,
    ) -> Result<(), OperatorFault> {
        assert!(matches!(pairing, Pairing::Nearest(_)));
        Err(OperatorFault::WrongBinding)
    }
}

#[test]
fn replacing_only_the_ordered_binder_changes_the_as_of_outcome() {
    let direct = run_factory::paired_columns(Off);
    let normal = crate::kernels::concepts::ordered_sets_binding::factory::new(
        Off,
        direct.clone(),
        crate::run::concepts::writers::factory::new(Off),
        crate::operator_catalog::concepts::output_binding::factory::new(
            Off,
            BaseWriter::default(),
            RowsWriter::default(),
            UnionWriter::default(),
        ),
    );
    let NodeTable::Materialized(rows) = run(OperatorName::AsOf, direct.clone(), normal).unwrap()
    else {
        panic!("expected paired output")
    };
    assert_eq!(rows.rows_as_words(), [[0, 0], [2, 2], [1, 1], [3, 3]]);
    let rejected = crate::operator_catalog::concepts::paired_columns::factory::new(
        Off,
        RefuseGroups(Off),
        crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
        CompositeProbeReader::default(),
    );
    let calls = Arc::new(AtomicUsize::default());
    let loans = Recorder::default();
    let replacement = TracePolicy {
        limit: 1,
        inner: crate::kernels::concepts::ordered_sets_binding::factory::new(
            ScanRecorder {
                scope: "sets",
                events: loans.clone(),
            },
            rejected,
            crate::run::concepts::writers::factory::new(Off),
            crate::operator_catalog::concepts::output_binding::factory::new(
                ScanRecorder {
                    scope: "sets",
                    events: loans.clone(),
                },
                BaseWriter::default(),
                RowsWriter::default(),
                UnionWriter::default(),
            ),
        ),
        calls: Arc::clone(&calls),
    };
    assert!(matches!(
        run(OperatorName::AsOf, direct, replacement),
        Err(OperatorFault::WrongBinding)
    ));
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(bindings(&loans), 1);
}

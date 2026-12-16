//! Recognize eligible native keys and preserve the archived declined forms.
#![cfg(test)]
use super::super::TREE_PROBE;
use crate::compare::types::Scalar;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::types::Evaluation;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::concepts::native_keyed::schema::{BucketedScan, NativePartner};
use crate::run::concepts::native_keyed::service::Probe;
use crate::run::concepts::native_keyed::service::ProbeQuery;
use crate::run::concepts::native_probe::interface::NativeProbeServicePort as _;
use crate::run::concepts::native_rows::interface::NativeRowsServicePort;
use crate::run::concepts::native_tables::interface::NativeTablesServicePort;
use crate::run::concepts::native_tables::schema::{
    BucketMaterialize, BucketScan, NativeProjection,
};
use crate::run::interface::RunServicePort;
use crate::run::service_test::Recording;
use crate::run::types::FileBuffers;
use crate::run::types::TestFrame;
use crate::test_tables::Store;
use crate::test_tables::TestTable;
use crate::test_worker::Work;
use crate::{
    cases, compare::types::Comparator, compare::types::Function,
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    prepare::types::PlanInput, prepare::types::TreeForm, prepare::types::TreeInput,
    run::types::NativeExtent, run::types::NodeTable, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use instrumentation::recording::{PointSnapshot, Snapshot, ThreadSnapshot};
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::types::{CellKind, CellWord, Position};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

const OWNER: &str = "crates/ryo/crates/derived/src/domain/native/service_test.rs";

fn equal(driver: u32, native: u32, kind: CellKind) -> Scalar {
    Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), driver.into(), kind)),
        Box::new(Scalar::Column(1.into(), native.into(), kind)),
    )
}

#[test]
fn domain_native_service_test_succeeds() {
    let span = equal(2, 4, CellKind::Span);
    cases::check(
        OWNER,
        "the_span_column_of_the_elements_is_a_span_lookup",
        &Some(Probe::Span {
            span: 2.into(),
            file: None,
        }),
        &Option::<Probe>::from(ProbeQuery(TreeForm::Elements, &span, 1_usize.into(), &[])),
    );
    cases::check(
        TREE_PROBE,
        "a_span_key_keeps_its_index",
        &Some(Probe::Span {
            span: 2.into(),
            file: None,
        }),
        &Option::<Probe>::from(ProbeQuery(TreeForm::Elements, &span, 1_usize.into(), &[])),
    );
    let node = equal(2, 0, CellKind::Node);
    cases::check(
        OWNER,
        "the_node_column_is_a_node_lookup",
        &Some(Probe::Parent(2.into())),
        &Option::<Probe>::from(ProbeQuery(TreeForm::Edges, &node, 1_usize.into(), &[])),
    );
    let file_span = Scalar::And(
        Box::new(equal(0, 3, CellKind::File)),
        Box::new(equal(1, 4, CellKind::Span)),
    );
    cases::check(
        OWNER,
        "the_file_and_stretch_columns_are_a_stretch_lookup",
        &Some(Probe::Span {
            file: Some(0.into()),
            span: 1.into(),
        }),
        &Option::<Probe>::from(ProbeQuery(
            TreeForm::Elements,
            &file_span,
            1_usize.into(),
            &[],
        )),
    );
    let span_file = Scalar::And(
        Box::new(equal(0, 4, CellKind::Span)),
        Box::new(equal(1, 3, CellKind::File)),
    );
    cases::check(
        OWNER,
        "the_stretch_and_file_columns_are_a_stretch_lookup_of_the_left_file_and_stretch",
        &Some(Probe::Span {
            file: Some(1.into()),
            span: 0.into(),
        }),
        &Option::<Probe>::from(ProbeQuery(
            TreeForm::Elements,
            &span_file,
            1_usize.into(),
            &[],
        )),
    );
    let ordinary = Scalar::And(
        Box::new(equal(0, 0, CellKind::Node)),
        Box::new(equal(1, 1, CellKind::Node)),
    );
    cases::check(
        OWNER,
        "an_unsupported_shape_declines_without_a_fault",
        &Some(Probe::Element(1.into())),
        &Option::<Probe>::from(ProbeQuery(TreeForm::Edges, &ordinary, 1_usize.into(), &[])),
    );
}

/// The retired derived dispatcher probed two numeric columns against Edges: no native lookup.
#[test]
fn original_unsupported_compound_edge_key() {
    let both = Scalar::And(
        Box::new(equal(0, 0, CellKind::Number)),
        Box::new(equal(1, 1, CellKind::Number)),
    );
    let control = equal(0, 0, CellKind::Node);
    assert_eq!(
        Option::<Probe>::from(ProbeQuery(TreeForm::Edges, &control, 1_usize.into(), &[])),
        Some(Probe::Parent(0.into()))
    );
    for (label, tail, expected) in [
        (
            "an_ordered_probe_keeps_its_index",
            Scalar::Compare(
                Comparator::Greater,
                Box::new(Scalar::Column(0.into(), 2.into(), CellKind::Number)),
                Box::new(Scalar::Column(1.into(), 2.into(), CellKind::Number)),
            ),
            Some(Probe::Parent(0.into())),
        ),
        (
            "a_fallible_right_filter_keeps_its_index",
            Scalar::Call(
                Function::Matches,
                vec![
                    Scalar::Column(1.into(), 3.into(), CellKind::Symbol),
                    Scalar::Value(CellKind::Symbol, 1.into()),
                ],
            ),
            None,
        ),
    ] {
        let condition = Scalar::And(Box::new(equal(0, 0, CellKind::Node)), Box::new(tail));
        cases::check(
            TREE_PROBE,
            label,
            &expected,
            &Option::<Probe>::from(ProbeQuery(TreeForm::Edges, &condition, 1_usize.into(), &[])),
        );
    }
    for origin in [
        "crates/ryo/crates/derived/src/domain/dispatch/service_test.rs",
        "crates/ryo/crates/derived/src/inbound/use_cases/build/use_case_test.rs",
    ] {
        cases::check(
            origin,
            "an_unsupported_native_shape_declines",
            &None,
            &Option::<Probe>::from(ProbeQuery(TreeForm::Edges, &both, 1_usize.into(), &[])),
        );
    }
    let span = equal(0, 4, CellKind::Span);
    cases::check(
        "crates/ryo/crates/derived/src/domain/contract/types/derived_payload/value_test.rs",
        "a_native_payload_reports_no_order",
        &Some(Probe::Span {
            span: 0.into(),
            file: None,
        }),
        &Option::<Probe>::from(ProbeQuery(TreeForm::Elements, &span, 1_usize.into(), &[])),
    );
}

fn bucket_worker()
-> Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>> {
    let shape = super::super::shape(&[("id", CellKind::Node), ("kind", CellKind::Symbol)]);
    let source = PlanInput::Tree(TreeInput {
        catalog: Relation::SyntaxTree,
        form: TreeForm::Elements,
        columns: &[],
        slot: 0.into(),
        relation: 0.into(),
    });
    test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(&OperatorCall::Base(0.into()), &[source])],
        std::slice::from_ref(&shape),
        Vec::new(),
        Off,
    )
    .unwrap()
}

#[test]
fn select_bucket_keeps_deferred_inputs_distinct_from_empty_matches_and_reader_failures() {
    let kit = Recorder::default();
    check(
        &super::super::super::factory::new(
            kit.clone(),
            // Isolate the keyed operation from its nested materializer in this snapshot.
            crate::run::concepts::native_tables::factory::new(Off),
        ),
        &kit,
    );
}
fn check<N>(native_keyed: &N, kit: &Recorder)
where
    N: NativeKeyedServicePort<Kit = Recorder>,
{
    assert_eq!(native_keyed.observer(), &Recording(Snapshot::default()));
    let mut work = bucket_worker();
    {
        let tree = work.input.tree.writer(1.into());
        tree.enter_node(0.into(), 0.into(), 0.into());
        tree.leave_node(1.into());
        let _root = tree.finished();
    }
    let kind = |word: u64| {
        Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Symbol)),
            Box::new(Scalar::Value(CellKind::Symbol, word.into())),
        )
    };
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let mut run = Evaluation {
        driver,
        program: &work.plan,
        node: work.node,
        buffers,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &[const { OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let slot = OnceCell::new();
    run.node = u32::MAX.into();
    assert_eq!(
        N::Probe::from((native_keyed, &mut run))
            .select_bucket(0.into(), (&kind(1)).into(), &slot)
            .err(),
        Some(OperatorFault::NotRun)
    );
    run.node = work.node;
    run.inputs.extent = NativeExtent::Filled;
    assert!(matches!(
        N::Probe::from((native_keyed, &mut run)).select_bucket(0.into(), (&kind(1)).into(), &slot),
        Ok(BucketedScan::Declined)
    ));
    run.inputs.extent = NativeExtent::Whole;
    run.inputs.grammar_kinds = TestTable::vocabulary([]);
    assert_eq!(
        N::Probe::from((native_keyed, &mut run))
            .select_bucket(0.into(), (&kind(1)).into(), &slot)
            .err(),
        Some(OperatorFault::Unbound)
    );
    run.inputs.grammar_kinds = TestTable::vocabulary([1.into()]);
    assert!(matches!(
        N::Probe::from((native_keyed, &mut run)).select_bucket(0.into(), (&kind(2)).into(), &slot),
        Ok(BucketedScan::Empty)
    ));
    assert!(slot.get().is_none());
    assert!(matches!(
        N::Probe::from((native_keyed, &mut run)).select_bucket(0.into(), (&kind(1)).into(), &slot),
        Ok(BucketedScan::Matched(_))
    ));
    assert_eq!(
        N::Probe::from((native_keyed, &mut run))
            .select_bucket(0.into(), (&kind(1)).into(), &slot)
            .err(),
        Some(OperatorFault::WrongBinding)
    );
    assert_eq!(u64::from(run.rows_in), 1);
    let mut damaged = bucket_worker().plan;
    damaged.0.nodes[0].source_shapes.clear();
    run.program = &damaged;
    assert_eq!(
        N::Probe::from((native_keyed, &mut run))
            .select_bucket(0.into(), (&kind(1)).into(), &slot)
            .err(),
        Some(OperatorFault::ShapeMismatch)
    );
    let point = PointSnapshot {
        calls: 7,
        counts: BTreeMap::new(),
        outcomes: BTreeMap::from([("Declined", 1), ("Matched", 1), ("Empty", 1), ("Failed", 4)]),
    };
    let thread = ThreadSnapshot {
        points: BTreeMap::from([(
            "ryo_operators::run::concepts::native_keyed::service::select_bucket",
            point,
        )]),
    };
    let expected = Recording(Snapshot {
        threads: HashMap::from([(std::thread::current().id(), thread)]),
    });
    assert_eq!(native_keyed.observer(), &expected);
    assert_eq!(kit.snapshot(), Ok(expected.0));
}

#[derive(Clone)]
struct CountedTables<T> {
    calls: Arc<AtomicUsize>,
    inner: T,
}
impl<T: NativeTablesServicePort> NativeTablesServicePort for CountedTables<T> {
    type Kit = T::Kit;
    fn observer(&self) -> &Self::Kit {
        self.inner.observer()
    }
    type Rows<'a, S, P, R>
        = CountedRows<T::Rows<'a, S, P, R>>
    where
        Self: 'a,
        S: Tables + 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}
struct CountedRows<T>(T);
impl<
    'a,
    T: NativeTablesServicePort,
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
>
    From<(
        &'a CountedTables<T>,
        &'a mut FileBuffers<S>,
        &'a P,
        &'a mut R,
    )> for CountedRows<T::Rows<'a, S, P, R>>
{
    fn from(
        (worker, buffers, inputs, resources): (
            &'a CountedTables<T>,
            &'a mut FileBuffers<S>,
            &'a P,
            &'a mut R,
        ),
    ) -> Self {
        let _previous = worker.calls.fetch_add(1, Ordering::Relaxed);
        Self(T::Rows::from((&worker.inner, buffers, inputs, resources)))
    }
}
impl<T: NativeRowsServicePort> NativeRowsServicePort for CountedRows<T> {
    type Table = T::Table;
    fn materialize(
        self,
        projection: NativeProjection<'_>,
        extent: NativeExtent,
        file: CellWord,
    ) -> Result<Self::Table, OperatorFault> {
        self.0.materialize(projection, extent, file)
    }
    fn materialize_bucket(
        self,
        scan: BucketScan<'_>,
    ) -> Result<BucketMaterialize<Self::Table>, OperatorFault> {
        self.0.materialize_bucket(scan)
    }
    fn project(
        self,
        projection: NativeProjection<'_>,
        extent: NativeExtent,
        file: CellWord,
        positions: &[Position],
    ) -> Result<Self::Table, OperatorFault> {
        self.0.project(projection, extent, file, positions)
    }
}

#[test]
fn bucket_and_partner_share_the_selected_materializer() {
    let calls = Arc::new(AtomicUsize::new(0));
    let native = crate::run::concepts::native_keyed::factory::new(
        Off,
        CountedTables {
            calls: Arc::clone(&calls),
            inner: crate::run::concepts::native_tables::factory::new(Off),
        },
    );
    check_both_paths(&native, &calls);
}
fn check_both_paths<N>(native: &N, calls: &AtomicUsize)
where
    N: NativeKeyedServicePort,
{
    let mut work = bucket_worker();
    let tree = work.input.tree.writer(1.into());
    tree.enter_node(0.into(), 0.into(), 0.into());
    tree.leave_node(1.into());
    let _root = tree.finished();
    work.input.grammar_kinds = TestTable::vocabulary([7.into()]);
    work.input.extent = NativeExtent::Whole;
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let mut run = Evaluation {
        driver,
        program: &work.plan,
        node: work.node,
        buffers,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &[const { OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let bucket = OnceCell::new();
    let condition = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Symbol)),
        Box::new(Scalar::Value(CellKind::Symbol, 7.into())),
    );
    assert!(matches!(
        N::Probe::from((native, &mut run)).select_bucket(0.into(), (&condition).into(), &bucket),
        Ok(BucketedScan::Matched(_))
    ));
    assert_eq!(bucket.get().unwrap().rows_as_words(), [[0, 7]]);
    assert_eq!(calls.load(Ordering::Relaxed), 1);

    let partner = OnceCell::new();
    let keys = TestTable::from_rows(&crate::test_dispatch::numeric_shape(1), &[&[0], &[0]]);
    let join = equal(0, 0, CellKind::Node);
    assert!(matches!(
        N::Probe::from((native, &mut run)).partner(
            (&join).into(),
            0.into(),
            &keys.reader(),
            &partner
        ),
        Ok(NativePartner::Matched(_))
    ));
    assert_eq!(partner.get().unwrap().rows_as_words(), [[0, 7]]);
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    assert_eq!(u64::from(run.rows_in), 2);
}

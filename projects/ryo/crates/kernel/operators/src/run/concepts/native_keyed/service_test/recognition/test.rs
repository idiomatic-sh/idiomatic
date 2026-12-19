//! Recognize eligible native keys and preserve the archived declined forms.
#![cfg(test)]
use super::super::TREE_PROBE;
use crate::compare::types::Scalar;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::kernels::types::Evaluation;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::native_keyed::interface::{
    NativeKeyedServicePort, NativePartnerProbeServicePort as _,
};
use crate::run::concepts::native_keyed::schema::{BucketedScan, NativePartner};
use crate::run::concepts::native_keyed::service::Probe;
use crate::run::concepts::native_keyed::service::ProbeQuery;
use crate::run::concepts::native_probe::interface::NativeProbeServicePort as _;
use crate::run::concepts::native_rows::interface::NativeRowsServicePort;
use crate::run::concepts::native_tables::interface::NativeTablesServicePort;
use crate::run::concepts::native_tables::schema::{
    BucketMaterialize, BucketScan, NativeProjection,
};
use crate::run::interface::RunServicePort as _;
use crate::run::types::FileBuffers;
use crate::run::types::TestFrame;
use crate::test_tables::TestTable;
use crate::{
    cases, compare::types::Comparator, compare::types::Function,
    operator_catalog::errors::OperatorFault, prepare::types::TreeForm, run::types::NativeExtent,
    run::types::NodeTable,
};
use instrumentation::Off;
use ryo_table::table::types::{CellKind, CellWord, Position};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use std::cell::OnceCell;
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
        FrameLoan<&'a mut FileBuffers<S>>,
        &'a P,
        &'a mut R,
    )> for CountedRows<T::Rows<'a, S, P, R>>
{
    fn from(
        (worker, buffers, inputs, resources): (
            &'a CountedTables<T>,
            FrameLoan<&'a mut FileBuffers<S>>,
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
    fn validate_empty(
        self,
        projection: NativeProjection<'_>,
        extent: NativeExtent,
    ) -> Result<(), OperatorFault> {
        self.0.validate_empty(projection, extent)
    }
}

#[test]
fn bucket_and_partner_share_the_selected_materializer() {
    let calls = Arc::new(AtomicUsize::new(0));
    let native = crate::run::concepts::native_keyed::factory::new(
        Off,
        CountedTables {
            calls: Arc::clone(&calls),
            inner: crate::run::concepts::native_tables::factory::new(
                Off,
                crate::run::concepts::writers::factory::new(Off),
            ),
        },
    );
    check_both_paths(&native, &calls);
}
fn check_both_paths<N>(native: &N, calls: &AtomicUsize)
where
    N: NativeKeyedServicePort,
{
    let mut work = super::super::bucket_worker();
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
    let expected_shape = super::super::shape(&[("id", CellKind::Node), ("kind", CellKind::Symbol)]);
    let expected = TestTable::from_rows(&expected_shape, &[&[0, 7]]);
    let BucketedScan::Matched(found) = N::Probe::from((native, &mut run))
        .select_bucket(0.into(), (&condition).into(), &bucket)
        .unwrap()
    else {
        panic!("the only element has kind 7");
    };
    assert_eq!(found.column, 1.into());
    assert_eq!(found.reader, expected.reader());
    assert_eq!(bucket.get().unwrap().rows_as_words(), [[0, 7]]);
    assert_eq!(calls.load(Ordering::Relaxed), 1);

    let partner = OnceCell::new();
    let keys = TestTable::from_rows(&crate::test_dispatch::numeric_shape(1), &[&[0], &[0]]);
    let join = equal(0, 0, CellKind::Node);
    let keys_reader = keys.reader();
    let NativePartner::Matched(reader) = N::PartnerProbe::from((native, &mut run, &keys_reader))
        .partner((&join).into(), 0.into(), &partner)
        .unwrap()
    else {
        panic!("both driving keys name the only element");
    };
    assert_eq!(reader, expected.reader());
    assert_eq!(partner.get().unwrap().rows_as_words(), [[0, 7]]);
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    assert_eq!(u64::from(run.rows_in), 2);
}

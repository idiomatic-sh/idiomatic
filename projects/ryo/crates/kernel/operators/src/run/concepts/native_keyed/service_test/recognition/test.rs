//! Recognize eligible native keys and preserve the archived declined forms.
#![cfg(test)]
use super::super::TREE_PROBE;
use crate::compare::types::Scalar;
use crate::run::concepts::native_keyed::service::{Probe, lookup};
use crate::{Comparator, TreeForm};
use ryo_table::table::types::CellKind;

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
    use crate::cases::check;
    let span = equal(2, 4, CellKind::Span);
    check(
        OWNER,
        "the_span_column_of_the_elements_is_a_span_lookup",
        &Some(Probe::Span {
            span: 2.into(),
            file: None,
        }),
        &lookup(TreeForm::Elements, &span, 1_usize.into(), &[]),
    );
    check(
        TREE_PROBE,
        "a_span_key_keeps_its_index",
        &Some(Probe::Span {
            span: 2.into(),
            file: None,
        }),
        &lookup(TreeForm::Elements, &span, 1_usize.into(), &[]),
    );
    let node = equal(2, 0, CellKind::Node);
    check(
        OWNER,
        "the_node_column_is_a_node_lookup",
        &Some(Probe::Parent(2.into())),
        &lookup(TreeForm::Edges, &node, 1_usize.into(), &[]),
    );
    let file_span = Scalar::And(
        Box::new(equal(0, 3, CellKind::File)),
        Box::new(equal(1, 4, CellKind::Span)),
    );
    check(
        OWNER,
        "the_file_and_stretch_columns_are_a_stretch_lookup",
        &Some(Probe::Span {
            file: Some(0.into()),
            span: 1.into(),
        }),
        &lookup(TreeForm::Elements, &file_span, 1_usize.into(), &[]),
    );
    let span_file = Scalar::And(
        Box::new(equal(0, 4, CellKind::Span)),
        Box::new(equal(1, 3, CellKind::File)),
    );
    check(
        OWNER,
        "the_stretch_and_file_columns_are_a_stretch_lookup_of_the_left_file_and_stretch",
        &Some(Probe::Span {
            file: Some(1.into()),
            span: 0.into(),
        }),
        &lookup(TreeForm::Elements, &span_file, 1_usize.into(), &[]),
    );
    let ordinary = Scalar::And(
        Box::new(equal(0, 0, CellKind::Node)),
        Box::new(equal(1, 1, CellKind::Node)),
    );
    check(
        OWNER,
        "an_unsupported_shape_declines_without_a_fault",
        &Some(Probe::Element(1.into())),
        &lookup(TreeForm::Edges, &ordinary, 1_usize.into(), &[]),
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
        lookup(TreeForm::Edges, &control, 1_usize.into(), &[]),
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
                crate::Function::Matches,
                vec![
                    Scalar::Column(1.into(), 3.into(), CellKind::Symbol),
                    Scalar::Value(CellKind::Symbol, 1.into()),
                ],
            ),
            None,
        ),
    ] {
        let condition = Scalar::And(Box::new(equal(0, 0, CellKind::Node)), Box::new(tail));
        crate::cases::check(
            TREE_PROBE,
            label,
            &expected,
            &lookup(TreeForm::Edges, &condition, 1_usize.into(), &[]),
        );
    }
    for origin in [
        "crates/ryo/crates/derived/src/domain/dispatch/service_test.rs",
        "crates/ryo/crates/derived/src/inbound/use_cases/build/use_case_test.rs",
    ] {
        crate::cases::check(
            origin,
            "an_unsupported_native_shape_declines",
            &None,
            &lookup(TreeForm::Edges, &both, 1_usize.into(), &[]),
        );
    }
    let span = equal(0, 4, CellKind::Span);
    crate::cases::check(
        "crates/ryo/crates/derived/src/domain/contract/types/derived_payload/value_test.rs",
        "a_native_payload_reports_no_order",
        &Some(Probe::Span {
            span: 0.into(),
            file: None,
        }),
        &lookup(TreeForm::Elements, &span, 1_usize.into(), &[]),
    );
}

fn bucket_worker() -> crate::test_worker::Work<
    instrumentation::Off,
    impl ryo_tree::tree_read::interface::TreeReadServicePort,
    impl ryo_symbols::intern::interface::InternServicePort,
    impl ryo_operators::prefix::interface::PrefixServicePort,
> {
    use crate::{OperatorCall, PlanInput, TreeInput, test_worker};
    let shape = super::super::shape(&[("id", CellKind::Node), ("kind", CellKind::Symbol)]);
    let source = PlanInput::Tree(TreeInput {
        catalog: ryo_relations::catalog::types::Relation::SyntaxTree,
        form: TreeForm::Elements,
        columns: &[],
        slot: 0.into(),
        relation: 0.into(),
    });
    test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        &[(&OperatorCall::Base(0.into()), &[source])],
        std::slice::from_ref(&shape),
        Vec::new(),
        instrumentation::Off,
    )
    .unwrap()
}

#[test]
fn select_bucket_keeps_deferred_inputs_distinct_from_empty_matches_and_reader_failures() {
    use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort as _;
    use crate::run::concepts::native_keyed::schema::BucketedScan;
    use crate::test_tables::TestTable;
    use crate::{NativeExtent, NodeTable, OperatorFault, test_worker};
    use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
    let kit = instrumentation::recording::Recorder::default();
    let kernels =
        test_worker::kernels(ryo_symbols::factory::new(instrumentation::Off), kit.clone());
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
    let mut run = crate::kernels::types::Evaluation {
        driver: &work.driver,
        program: &work.plan,
        node: work.node,
        buffers: &mut work.worker,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &[const { std::cell::OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let slot = std::cell::OnceCell::new();
    run.node = u32::MAX.into();
    assert_eq!(
        kernels
            .select_bucket(&mut run, 0.into(), &kind(1), &slot)
            .err(),
        Some(OperatorFault::NotRun)
    );
    run.node = work.node;
    run.inputs.extent = NativeExtent::Filled;
    assert!(matches!(
        kernels.select_bucket(&mut run, 0.into(), &kind(1), &slot),
        Ok(BucketedScan::Declined)
    ));
    run.inputs.extent = NativeExtent::Whole;
    run.inputs.grammar_kinds = TestTable::vocabulary([]);
    assert_eq!(
        kernels
            .select_bucket(&mut run, 0.into(), &kind(1), &slot)
            .err(),
        Some(OperatorFault::Unbound)
    );
    run.inputs.grammar_kinds = TestTable::vocabulary([1.into()]);
    assert!(matches!(
        kernels.select_bucket(&mut run, 0.into(), &kind(2), &slot),
        Ok(BucketedScan::Empty)
    ));
    assert!(slot.get().is_none());
    assert!(matches!(
        kernels.select_bucket(&mut run, 0.into(), &kind(1), &slot),
        Ok(BucketedScan::Matched(_))
    ));
    assert_eq!(
        kernels
            .select_bucket(&mut run, 0.into(), &kind(1), &slot)
            .err(),
        Some(OperatorFault::WrongBinding)
    );
    assert_eq!(u64::from(run.rows_in), 1);
    let mut damaged = bucket_worker().plan;
    damaged.as_mut().nodes[0].source_shapes.clear();
    run.program = &damaged;
    assert_eq!(
        kernels
            .select_bucket(&mut run, 0.into(), &kind(1), &slot)
            .err(),
        Some(OperatorFault::ShapeMismatch)
    );
    let snapshot = kit.snapshot().expect("each bucket attempt closes");
    let measured = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::native_keyed::service::select_bucket"];
    assert_eq!(measured.calls, 7);
    for name in ["Declined", "Matched", "Empty"] {
        assert_eq!(measured.outcomes[name], 1);
    }
    assert_eq!(measured.outcomes["Failed"], 4);
}

use ryo_tree::tree_read::interface::TreeReadServicePort as _;

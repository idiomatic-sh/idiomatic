//! Match all original native query forms and run projected joins against physical tree data.
use super::interface::{NativeKeyedServicePort, NativePartnerProbeServicePort as _};
use super::schema::BucketedScan;
use crate::compare::types::Scalar;
use crate::kernels::types::Evaluation;
use crate::prepare::types_test as prepared;
use crate::run::concepts::native_probe::interface::NativeProbeServicePort as _;
use crate::run::interface::RunServicePort;
use crate::run::service_test::Recording;
use crate::run::types::TestFrame;
use crate::test_tables::{Store, TestTable};
use crate::test_worker::Work;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    compare::types::Comparator, compare::types::ExpressionColumn, compare::types::ExpressionPair,
    compare::types::PlanConstant, compare::types::PlanExpression, compare::types::RowComparison,
    compare::types::SourceAlias, operands::types::CountMark, operands::types::ProbeMark,
    operands::types::RowCondition, operands::types::SelectSource, operands::types::SelectedColumns,
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::SelectArguments, prepare::types::PlanInput, prepare::types::TreeForm,
    prepare::types::TreeInput, run::types::NativeExtent, run::types::NodeTable,
    run::types::TextCarriage, test_worker as run_factory,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use instrumentation::recording::{PointSnapshot, Snapshot, ThreadSnapshot};
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::{EmbeddedMapping, EmbeddedText};
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap};
#[cfg(test)]
mod recognition;

const TREE_PROBE: &str = "crates/ryo/crates/operators/src/domain/physical_plan/collections/rewrites/tree_probe/item_test.rs";

fn bucket_worker()
-> Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>> {
    let shape = shape(&[("id", CellKind::Node), ("kind", CellKind::Symbol)]);
    let source = PlanInput::Tree(TreeInput {
        catalog: Relation::SyntaxTree,
        form: TreeForm::Elements,
        columns: &[],
        slot: 0.into(),
        relation: 0.into(),
    });
    run_factory::restore_graph(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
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
        &super::factory::new(
            kit.clone(),
            // Isolate the keyed operation from its nested materializer in this snapshot.
            crate::run::concepts::native_tables::factory::new(
                Off,
                crate::run::concepts::writers::factory::new(Off),
            ),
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
    // A missing plan refuses the partner before any bucket selection is recorded.
    let partner = OnceCell::new();
    let driving = TestTable::from_rows(&crate::test_dispatch::numeric_shape(1), &[&[0]]);
    let driving_reader = driving.reader();
    assert_eq!(
        N::PartnerProbe::from((native_keyed, &mut run, &driving_reader))
            .partner((&kind(1)).into(), 0.into(), &partner)
            .err(),
        Some(OperatorFault::NotRun)
    );
    assert!(partner.get().is_none());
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
    assert_eq!(
        slot.get().expect("one native row").rows_as_words(),
        [[0, 1]]
    );
    assert_eq!(u64::from(run.rows_in), 1);
    let mut damaged = bucket_worker().plan;
    prepared::edit_graph(&mut damaged).nodes[0]
        .source_shapes
        .clear();
    run.program = &damaged;
    assert_eq!(
        N::Probe::from((native_keyed, &mut run))
            .select_bucket(0.into(), (&kind(1)).into(), &slot)
            .err(),
        Some(OperatorFault::ShapeMismatch)
    );
    let expected = expected_bucket_calls();
    assert_eq!(native_keyed.observer(), &expected);
    assert_eq!(kit.snapshot(), Ok(expected.0));
}

fn expected_bucket_calls() -> Recording {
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
    Recording(Snapshot {
        threads: HashMap::from([(std::thread::current().id(), thread)]),
    })
}

fn shape(columns: &[(&str, CellKind)]) -> Shape {
    columns
        .iter()
        .map(|&(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .collect::<Vec<_>>()
        .into()
}
fn test_equal(left: &str, right: &str) -> PlanExpression {
    let named = |name: &str| {
        Box::new(PlanExpression::Column(ExpressionColumn {
            column: name.to_owned().into(),
            alias: SourceAlias::Unwritten,
        }))
    };
    PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: named(left),
        right: named(right),
    })
}
fn native_select(condition: PlanExpression, probe: ProbeMark) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: [0, 1]
            .map(|number| SelectSource {
                step: number.into(),
                alias: SourceAlias::Unwritten,
            })
            .to_vec(),
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(condition.into()),
        count: CountMark::Unmarked,
        probe,
    })
}

#[test]
fn projected_file_and_span_reads_preserve_duplicate_drivers_and_exact_endpoints() {
    let driver = shape(&[
        ("requested_file", CellKind::File),
        ("requested_span", CellKind::Span),
    ]);
    let projected = shape(&[
        ("span", CellKind::Span),
        ("id", CellKind::Node),
        ("file", CellKind::File),
    ]);
    let spans = [4.into(), 0.into(), 3.into()];
    let table = TestTable::from_rows(&driver, &[&[0, 2], &[0, 2], &[7, 2], &[0, 1], &[0, 6]]);
    let fallback = TestTable::from_rows(&projected, &[&[3, 0, 0], &[1, 1, 0], &[2, 2, 0]]);
    let call = native_select(
        PlanExpression::And(ExpressionPair {
            left: Box::new(test_equal("requested_span", "span")),
            right: Box::new(test_equal("requested_file", "file")),
        }),
        ProbeMark::Unmarked,
    );
    let physical = TreeInput {
        catalog: Relation::SyntaxTree,
        form: TreeForm::Elements,
        relation: 1.into(),
        slot: 0.into(),
        columns: &spans,
    };
    for (source, input_count) in [
        (PlanInput::Tree(physical), 7),
        (PlanInput::Supplied(1.into()), 8),
    ] {
        let recorder = Recorder::default();
        let mut work = run_factory::restore_graph(
            run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &[(&call, &[PlanInput::Supplied(0.into()), source])],
            &[driver.clone(), projected.clone()],
            vec![table.clone(), fallback.clone()],
            recorder.clone(),
        )
        .expect("declared tree projection");
        let writer = work.input.tree.writer(1.into());
        writer.enter_node(0.into(), 0.into(), 0.into());
        writer.token(0.into(), 0.into(), 0.into(), 1.into());
        writer.token(0.into(), 0.into(), 0.into(), 2.into());
        writer.leave_node(3.into());
        let _tree = writer.finished();
        work.input.extent = NativeExtent::Whole;
        let NodeTable::Materialized(answer) =
            crate::test_dispatch::execute_with_driver_cursors(recorder.clone(), work)
                .expect("joined")
        else {
            panic!("no result")
        };
        crate::cases::check(
            TREE_PROBE,
            "two_key_columns_keep_their_index",
            &vec![
                vec![0, 2, 2, 2, 0],
                vec![0, 2, 2, 2, 0],
                vec![0, 1, 1, 1, 0],
            ],
            &answer.rows_as_words(),
        );
        let snapshot = recorder.snapshot().expect("instrumented select");
        let points = &snapshot.threads[&std::thread::current().id()].points;
        assert_eq!(
            points["operators.kernel.select"].counts["rows_in"],
            input_count
        );
    }
}

/// Execute the same join through either the direct native key or a full native materialization.
/// The conjunction repeats the equality solely to exercise the unoptimized public path.
fn native_join(
    form: TreeForm,
    projected: &Shape,
    physical: &[ColumnNumber],
    requests: (&str, &[&[u64]]),
    extent: NativeExtent,
    repeat: bool,
    probe: ProbeMark,
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let (key, wanted) = requests;
    let driver = shape(&[("wanted", CellKind::Node)]);
    let condition = if repeat {
        PlanExpression::And(ExpressionPair {
            left: Box::new(test_equal("wanted", key)),
            right: Box::new(test_equal("wanted", key)),
        })
    } else {
        test_equal("wanted", key)
    };
    let call = native_select(condition, probe);
    let source = PlanInput::Tree(TreeInput {
        catalog: if form == TreeForm::Edges {
            Relation::SyntaxChild
        } else {
            Relation::SyntaxTree
        },
        form,
        relation: 1.into(),
        slot: 0.into(),
        columns: physical,
    });
    let driving = TestTable::from_rows(&driver, wanted);
    let mut work = run_factory::restore_graph(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(&call, &[PlanInput::Supplied(0.into()), source])],
        &[driver, projected.clone()],
        vec![driving],
        Off,
    )?;
    let writer = work.input.tree.writer(2.into());
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.decoded_token(2.into(), 0.into(), 0.into(), 1.into(), "discarded".into());
    writer.leave_node(1.into());
    let attached = writer.embed(
        0.into(),
        EmbeddedText {
            text: "X".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    assert_eq!(u32::from(attached.0), 2);
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.decoded_token(2.into(), 0.into(), 0.into(), 1.into(), "selected".into());
    writer.leave_node(1.into());
    let _completed = writer.finished();
    work.input.extent = extent;
    work.input.text_policy = vec![
        TextCarriage::Omitted,
        TextCarriage::Omitted,
        TextCarriage::Carries,
    ];
    match run_factory::execute(&mut work)? {
        NodeTable::Materialized(result) => Ok(result.rows_as_words()),
        NodeTable::Empty => Ok(Vec::new()),
        NodeTable::Absent => panic!("requested result was absent"),
    }
}

#[test]
fn native_edge_keys_match_full_reads_for_file_and_embedded_children() {
    let projected = shape(&[("child", CellKind::Node), ("parent", CellKind::Node)]);
    let physical = [1.into(), 0.into()];
    let wanted: &[&[u64]] = &[
        &[0],
        &[0],
        &[2],
        &[1],
        &[u64::MAX],
        &[u64::from(u32::MAX) + 1],
    ];
    for (extent, key, expected) in [
        (
            NativeExtent::Own,
            "parent",
            vec![vec![0, 1, 0], vec![0, 1, 0]],
        ),
        (
            NativeExtent::Whole,
            "parent",
            vec![
                vec![0, 1, 0],
                vec![0, 2, 0],
                vec![0, 1, 0],
                vec![0, 2, 0],
                vec![2, 3, 2],
            ],
        ),
        (NativeExtent::Own, "child", vec![vec![1, 1, 0]]),
        (
            NativeExtent::Whole,
            "child",
            vec![vec![2, 2, 0], vec![1, 1, 0]],
        ),
    ] {
        for mark in [ProbeMark::Unmarked, ProbeMark::Probed(1.into())] {
            let full = native_join(
                TreeForm::Edges,
                &projected,
                &physical,
                (key, wanted),
                extent,
                true,
                mark.clone(),
            )
            .expect("full native rows");
            if matches!(mark, ProbeMark::Unmarked) {
                assert_eq!(full, expected);
            }
            let indexed = native_join(
                TreeForm::Edges,
                &projected,
                &physical,
                (key, wanted),
                extent,
                false,
                mark,
            )
            .expect("indexed native rows");
            crate::cases::check(
                TREE_PROBE,
                if key == "parent" {
                    "syntax_child_by_parent_reads_the_tree"
                } else {
                    "syntax_child_by_child_reads_the_tree"
                },
                &full,
                &indexed,
            );
        }
    }
}

#[test]
fn no_match_preserves_projection_and_grammar_refusals() {
    let projected = shape(&[("id", CellKind::Node), ("payload", CellKind::Symbol)]);
    for (columns, fault) in [
        ([0.into(), 9.into()], OperatorFault::ShapeMismatch),
        ([0.into(), 1.into()], OperatorFault::Unbound),
    ] {
        for repeat in [false, true] {
            let result = native_join(
                TreeForm::Elements,
                &projected,
                &columns,
                ("id", &[&[99]]),
                NativeExtent::Whole,
                repeat,
                ProbeMark::Unmarked,
            );
            assert_eq!(result, Err(fault.clone()));
        }
    }
}

#[test]
fn decoded_spelling_ids_intern_matched_tree_rows_with_exact_text() -> Result<(), OperatorFault> {
    let projection = shape(&[("id", CellKind::Node), ("text", CellKind::Symbol)]);
    for full in [false, true] {
        let rows = native_join(
            TreeForm::Elements,
            &projection,
            &[0.into(), 2.into()],
            ("id", &[&[3]]),
            NativeExtent::Whole,
            full,
            ProbeMark::Unmarked,
        )?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0][0], 3);
        assert_eq!(rows[0][1], 3);
    }
    // Verify the decoded text of the matched row directly through the dictionary.
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let _empty = fixture_words.intern(&mut dict, b"".as_slice().into());
    let driver = shape(&[("wanted", CellKind::Node)]);
    let physical = [0.into(), 2.into()];
    let call = native_select(test_equal("wanted", "id"), ProbeMark::Unmarked);
    let source = PlanInput::Tree(TreeInput {
        catalog: Relation::SyntaxTree,
        form: TreeForm::Elements,
        relation: 1.into(),
        slot: 0.into(),
        columns: &physical,
    });
    let recorder = Recorder::default();
    let mut work = run_factory::using_dictionary(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(&call, &[PlanInput::Supplied(0.into()), source])],
        &[driver.clone(), projection],
        vec![TestTable::from_rows(&driver, &[&[3]])],
        recorder,
        dict,
    )?;
    let writer = work.input.tree.writer(2.into());
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.decoded_token(2.into(), 0.into(), 0.into(), 1.into(), "discarded".into());
    writer.leave_node(1.into());
    let _attached = writer.embed(
        0.into(),
        EmbeddedText {
            text: "X".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.decoded_token(2.into(), 0.into(), 0.into(), 1.into(), "selected".into());
    writer.leave_node(1.into());
    let _root = writer.finished();
    work.input.extent = NativeExtent::Whole;
    work.input.text_policy = vec![
        TextCarriage::Omitted,
        TextCarriage::Omitted,
        TextCarriage::Carries,
    ];
    let NodeTable::Materialized(result) = run_factory::execute(&mut work)? else {
        panic!("expected matched text row");
    };
    let rows = result.rows_as_words();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][0], 3);
    assert_eq!(rows[0][1], 3);
    let sym = ryo_symbols::lookup::types::TextId::from(u32::try_from(rows[0][2]).unwrap());
    assert_eq!(
        <&[u8]>::from(fixture_words.text(&work.context.dictionary, sym)),
        b"selected",
    );
    Ok(())
}

#[test]
fn native_kind_bucket_scan_reads_only_matching_elements() {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let elem_shape = shape(&[("id", CellKind::Node), ("kind", CellKind::Symbol)]);
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let kind_words = ["root", "fn", "id", "call", "lit"]
        .iter()
        .map(|name| {
            u64::from(u32::from(
                fixture_words.intern(&mut dict, name.as_bytes().into()),
            ))
        })
        .collect::<Vec<_>>();
    let elem_call = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::In(ExpressionPair {
                left: Box::new(PlanExpression::Column(ExpressionColumn {
                    column: "kind".to_owned().into(),
                    alias: SourceAlias::Unwritten,
                })),
                right: Box::new(PlanExpression::List(vec![
                    PlanExpression::Literal(PlanConstant::Text("fn".to_owned().into())),
                    PlanExpression::Literal(PlanConstant::Text("call".to_owned().into())),
                ])),
            })
            .into(),
        ),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    });
    let elem_cols = [0.into(), 1.into()];
    let recorder = Recorder::default();
    let mut work = run_factory::using_dictionary(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(
            &elem_call,
            &[PlanInput::Tree(TreeInput {
                catalog: Relation::SyntaxTree,
                form: TreeForm::Elements,
                relation: 0.into(),
                slot: 0.into(),
                columns: &elem_cols,
            })],
        )],
        &[elem_shape],
        Vec::new(),
        recorder.clone(),
        dict,
    )
    .expect("bucket elem select binds");
    work.input.grammar_kinds = TestTable::vocabulary(kind_words.iter().copied().map(Into::into));
    work.input.extent = NativeExtent::Whole;
    let writer = work.input.tree.writer(6.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.enter_node(1.into(), 1.into(), 0.into());
    writer.token(2.into(), 2.into(), 0.into(), 1.into());
    writer.leave_node(1.into());
    writer.enter_node(3.into(), 1.into(), 1.into());
    writer.token(2.into(), 0.into(), 1.into(), 2.into());
    writer.token(4.into(), 0.into(), 2.into(), 3.into());
    writer.leave_node(3.into());
    writer.leave_node(3.into());
    let _done = writer.finished();

    let NodeTable::Materialized(result) =
        run_factory::execute(&mut work).expect("bucket elem select runs")
    else {
        panic!("expected bucketed kind rows");
    };
    assert_eq!(
        result.rows_as_words(),
        vec![vec![1, kind_words[1]], vec![2, kind_words[3]]]
    );
    let snapshot = recorder.snapshot().expect("recorded");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["operators.kernel.select"].counts["rows_in"], 2);
}

#[test]
fn native_field_bucket_scan_reads_only_matching_edges() {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let edge_shape = shape(&[
        ("parent", CellKind::Node),
        ("child", CellKind::Node),
        ("field", CellKind::Symbol),
    ]);
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let field_words = ["", "body", "name"]
        .iter()
        .map(|name| {
            u64::from(u32::from(
                fixture_words.intern(&mut dict, name.as_bytes().into()),
            ))
        })
        .collect::<Vec<_>>();
    let edge_call = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(PlanExpression::Column(ExpressionColumn {
                    column: "field".to_owned().into(),
                    alias: SourceAlias::Unwritten,
                })),
                right: Box::new(PlanExpression::Literal(PlanConstant::Text(
                    "name".to_owned().into(),
                ))),
            })
            .into(),
        ),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    });
    let edge_cols = [0.into(), 1.into(), 3.into()];
    let recorder = Recorder::default();
    let mut work = run_factory::using_dictionary(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(
            &edge_call,
            &[PlanInput::Tree(TreeInput {
                catalog: Relation::SyntaxChild,
                form: TreeForm::Edges,
                relation: 0.into(),
                slot: 0.into(),
                columns: &edge_cols,
            })],
        )],
        &[edge_shape],
        Vec::new(),
        recorder.clone(),
        dict,
    )
    .expect("bucket edge select binds");
    work.input.grammar_fields = TestTable::vocabulary(field_words.iter().copied().map(Into::into));
    work.input.extent = NativeExtent::Whole;
    let writer = work.input.tree.writer(6.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.enter_node(1.into(), 1.into(), 0.into());
    writer.token(2.into(), 2.into(), 0.into(), 1.into());
    writer.leave_node(1.into());
    writer.enter_node(3.into(), 1.into(), 1.into());
    writer.token(2.into(), 0.into(), 1.into(), 2.into());
    writer.leave_node(2.into());
    writer.leave_node(2.into());
    let _done = writer.finished();
    let NodeTable::Materialized(edge_result) =
        run_factory::execute(&mut work).expect("bucket edge select runs")
    else {
        panic!("expected bucketed field rows");
    };
    assert_eq!(edge_result.rows_as_words().len(), 1);
    assert_eq!(edge_result.rows_as_words()[0][2], field_words[2]);
    let snap = recorder.snapshot().expect("recorded");
    let pts = &snap.threads[&std::thread::current().id()].points;
    assert_eq!(pts["operators.kernel.select"].counts["rows_in"], 1);
}

#[test]
fn native_keyed_projects_kind_and_field_under_multi_conjunct_predicate() {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let kind_words = ["root", "fn", "id"]
        .iter()
        .map(|name| {
            u64::from(u32::from(
                fixture_words.intern(&mut dict, name.as_bytes().into()),
            ))
        })
        .collect::<Vec<_>>();
    let driver_shape = shape(&[("wanted", CellKind::Node)]);
    let elem_shape = shape(&[("id", CellKind::Node), ("kind", CellKind::Symbol)]);
    let condition = PlanExpression::And(ExpressionPair {
        left: Box::new(PlanExpression::Compare(RowComparison {
            comparator: Comparator::Equal,
            left: Box::new(PlanExpression::Column(ExpressionColumn {
                column: "kind".to_owned().into(),
                alias: SourceAlias::Unwritten,
            })),
            right: Box::new(PlanExpression::Literal(PlanConstant::Text(
                "fn".to_owned().into(),
            ))),
        })),
        right: Box::new(test_equal("wanted", "id")),
    });
    let call = native_select(condition, ProbeMark::Unmarked);
    let cols = [0.into(), 1.into()];
    let recorder = Recorder::default();
    let mut work = run_factory::using_dictionary(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(
            &call,
            &[
                PlanInput::Supplied(0.into()),
                PlanInput::Tree(TreeInput {
                    catalog: Relation::SyntaxTree,
                    form: TreeForm::Elements,
                    relation: 1.into(),
                    slot: 0.into(),
                    columns: &cols,
                }),
            ],
        )],
        &[driver_shape.clone(), elem_shape],
        vec![TestTable::from_rows(&driver_shape, &[&[1]])],
        recorder.clone(),
        dict,
    )
    .expect("native keyed with kind binds");
    work.input.grammar_kinds = TestTable::vocabulary(kind_words.iter().copied().map(Into::into));
    work.input.extent = NativeExtent::Whole;
    let writer = work.input.tree.writer(4.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.token(2.into(), 0.into(), 0.into(), 1.into());
    writer.leave_node(1.into());
    writer.enter_node(1.into(), 0.into(), 1.into());
    writer.leave_node(2.into());
    writer.leave_node(2.into());
    let _done = writer.finished();

    let NodeTable::Materialized(result) =
        run_factory::execute(&mut work).expect("native keyed with kind runs")
    else {
        panic!("expected joined kind row");
    };
    assert_eq!(result.rows_as_words(), vec![vec![1, 1, kind_words[1]]]);
    let snap = recorder.snapshot().expect("recorded");
    let pts = &snap.threads[&std::thread::current().id()].points;
    // 1 driving row + 1 keyed partner row = 2 (NOT 1 + 4 full tree rows!).
    assert_eq!(pts["operators.kernel.select"].counts["rows_in"], 2);
}

#[test]
fn base_wrapped_tree_select_uses_bucket_without_materializing_base() {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let elem_shape = shape(&[("id", CellKind::Node), ("kind", CellKind::Symbol)]);
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let kind_words = ["root", "fn", "id", "call", "lit"]
        .iter()
        .map(|name| {
            u64::from(u32::from(
                fixture_words.intern(&mut dict, name.as_bytes().into()),
            ))
        })
        .collect::<Vec<_>>();

    let eq_kind = |name: &str| {
        PlanExpression::Compare(RowComparison {
            comparator: Comparator::Equal,
            left: Box::new(PlanExpression::Column(ExpressionColumn {
                column: "kind".to_owned().into(),
                alias: SourceAlias::Unwritten,
            })),
            right: Box::new(PlanExpression::Literal(PlanConstant::Text(
                name.to_owned().into(),
            ))),
        })
    };
    let base_call = OperatorCall::Base(0.into());
    let select_call = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::Or(ExpressionPair {
                left: Box::new(eq_kind("fn")),
                right: Box::new(eq_kind("call")),
            })
            .into(),
        ),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    });
    let elem_cols = [0.into(), 1.into()];
    let recorder = Recorder::default();
    let mut work = run_factory::using_dictionary(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (
                &base_call,
                &[PlanInput::Tree(TreeInput {
                    catalog: Relation::SyntaxTree,
                    form: TreeForm::Elements,
                    relation: 0.into(),
                    slot: 0.into(),
                    columns: &elem_cols,
                })],
            ),
            (&select_call, &[PlanInput::Node(0.into())]),
        ],
        &[elem_shape],
        Vec::new(),
        recorder.clone(),
        dict,
    )
    .expect("base + select binds");
    work.input.grammar_kinds = TestTable::vocabulary(kind_words.iter().copied().map(Into::into));
    work.input.extent = NativeExtent::Whole;
    let writer = work.input.tree.writer(6.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.enter_node(1.into(), 1.into(), 0.into());
    writer.token(2.into(), 2.into(), 0.into(), 1.into());
    writer.leave_node(1.into());
    writer.enter_node(3.into(), 1.into(), 1.into());
    writer.token(2.into(), 0.into(), 1.into(), 2.into());
    writer.token(4.into(), 0.into(), 2.into(), 3.into());
    writer.leave_node(3.into());
    writer.leave_node(3.into());
    let _done = writer.finished();

    let NodeTable::Materialized(result) =
        run_factory::execute(&mut work).expect("select over base runs")
    else {
        panic!("expected bucketed rows");
    };
    assert_eq!(
        result.rows_as_words(),
        vec![vec![1, kind_words[1]], vec![2, kind_words[3]]]
    );
    // Node 0 (Base) MUST NOT have been materialized!
    assert!(matches!(
        work.worker.rows(0.into()),
        crate::run::types::NodeRows::Absent
    ));
    let snap = recorder.snapshot().expect("recorded");
    let pts = &snap.threads[&std::thread::current().id()].points;
    assert!(!pts.contains_key("operators.kernel.base"));
    assert_eq!(pts["operators.kernel.select"].counts["rows_in"], 2);
}

#[test]
fn base_wrapped_tree_partner_join_fires_without_materializing_base() {
    let driver_shape = shape(&[("wanted", CellKind::Node)]);
    let edge_shape = shape(&[("parent", CellKind::Node), ("child", CellKind::Node)]);
    let base_call = OperatorCall::Base(1.into());
    let join_call = native_select(test_equal("wanted", "parent"), ProbeMark::Unmarked);
    let edge_cols = [0.into(), 1.into()];
    let recorder = Recorder::default();
    let mut work = run_factory::restore_graph(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (
                &base_call,
                &[PlanInput::Tree(TreeInput {
                    catalog: Relation::SyntaxChild,
                    form: TreeForm::Edges,
                    relation: 1.into(),
                    slot: 0.into(),
                    columns: &edge_cols,
                })],
            ),
            (
                &join_call,
                &[PlanInput::Supplied(0.into()), PlanInput::Node(0.into())],
            ),
        ],
        &[driver_shape.clone(), edge_shape],
        vec![TestTable::from_rows(&driver_shape, &[&[1]])],
        recorder.clone(),
    )
    .expect("base + join binds");
    work.input.extent = NativeExtent::Whole;
    let writer = work.input.tree.writer(6.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.token(2.into(), 0.into(), 0.into(), 1.into());
    writer.token(2.into(), 0.into(), 1.into(), 2.into());
    writer.leave_node(2.into());
    writer.token(2.into(), 0.into(), 2.into(), 3.into());
    writer.leave_node(3.into());
    let _done = writer.finished();

    let NodeTable::Materialized(result) =
        run_factory::execute(&mut work).expect("partner join over base runs")
    else {
        panic!("expected joined rows");
    };
    assert_eq!(result.rows_as_words(), vec![vec![1, 1, 2], vec![1, 1, 3]]);
    assert!(matches!(
        work.worker.rows(0.into()),
        crate::run::types::NodeRows::Absent
    ));
    let snap = recorder.snapshot().expect("recorded");
    let pts = &snap.threads[&std::thread::current().id()].points;
    assert!(!pts.contains_key("operators.kernel.base"));
    // 1 driving row + 2 matched child rows = 3 (NOT 1 + 4 all edges!).
    assert_eq!(pts["operators.kernel.select"].counts["rows_in"], 3);
}

#[test]
fn folded_28_leaf_or_over_base_tree_triggers_select_bucket() {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let elem_shape = shape(&[("id", CellKind::Node), ("kind", CellKind::Symbol)]);
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let mut kind_words = Vec::with_capacity(30);
    for idx in 0..30_usize {
        kind_words.push(u64::from(u32::from(
            fixture_words.intern(&mut dict, format!("kind_{idx}").as_bytes().into()),
        )));
    }
    let eq_kind = |idx: usize| {
        PlanExpression::Compare(RowComparison {
            comparator: Comparator::Equal,
            left: Box::new(PlanExpression::Column(ExpressionColumn {
                column: "kind".to_owned().into(),
                alias: SourceAlias::Unwritten,
            })),
            right: Box::new(PlanExpression::Literal(PlanConstant::Text(
                format!("kind_{idx}").into(),
            ))),
        })
    };
    let mut cond = eq_kind(1);
    for idx in 2..=28 {
        cond = PlanExpression::Or(ExpressionPair {
            left: Box::new(cond),
            right: Box::new(eq_kind(idx)),
        });
    }
    let base_call = OperatorCall::Base(0.into());
    let select_call = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(cond.into()),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    });
    let elem_cols = [0.into(), 1.into()];
    let recorder = Recorder::default();
    let mut work = run_factory::using_dictionary(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (
                &base_call,
                &[PlanInput::Tree(TreeInput {
                    catalog: Relation::SyntaxTree,
                    form: TreeForm::Elements,
                    relation: 0.into(),
                    slot: 0.into(),
                    columns: &elem_cols,
                })],
            ),
            (&select_call, &[PlanInput::Node(0.into())]),
        ],
        &[elem_shape],
        Vec::new(),
        recorder.clone(),
        dict,
    )
    .expect("28-leaf Or over Base binds");
    work.input.grammar_kinds = TestTable::vocabulary(kind_words.iter().copied().map(Into::into));
    work.input.extent = NativeExtent::Whole;
    let writer = work.input.tree.writer(5.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.token(5.into(), 0.into(), 0.into(), 1.into());
    writer.token(29.into(), 0.into(), 1.into(), 2.into());
    writer.token(28.into(), 0.into(), 2.into(), 3.into());
    writer.leave_node(3.into());
    let _done = writer.finished();

    let NodeTable::Materialized(result) =
        run_factory::execute(&mut work).expect("28-leaf Or select runs")
    else {
        panic!("expected bucketed rows");
    };
    assert_eq!(
        result.rows_as_words(),
        vec![vec![1, kind_words[5]], vec![3, kind_words[28]]]
    );
    assert!(matches!(
        work.worker.rows(0.into()),
        crate::run::types::NodeRows::Absent
    ));
    let snap = recorder.snapshot().expect("recorded");
    let pts = &snap.threads[&std::thread::current().id()].points;
    assert!(!pts.contains_key("operators.kernel.base"));
    assert_eq!(pts["operators.kernel.select"].counts["rows_in"], 2);
}

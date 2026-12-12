//! Match all original native query forms and run projected joins against physical tree data.
#[cfg(test)]
mod recognition;
use crate::test_tables::TestTable;
use crate::{Comparator, TreeForm};
use ryo_table::{CellKind, Shape, ShapeColumn};

const TREE_PROBE: &str = "crates/ryo/crates/operators/src/domain/physical_plan/collections/rewrites/tree_probe/item_test.rs";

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
fn test_equal(left: &str, right: &str) -> crate::PlanExpression {
    let named = |name: &str| {
        Box::new(crate::PlanExpression::Column(crate::ExpressionColumn {
            column: name.to_owned().into(),
            alias: crate::SourceAlias::Unwritten,
        }))
    };
    crate::PlanExpression::Compare(crate::RowComparison {
        comparator: Comparator::Equal,
        left: named(left),
        right: named(right),
    })
}
fn native_select(condition: crate::PlanExpression, probe: crate::ProbeMark) -> crate::OperatorCall {
    crate::OperatorCall::Select(crate::SelectArguments {
        sources: [0, 1]
            .map(|number| crate::SelectSource {
                step: number.into(),
                alias: crate::SourceAlias::Unwritten,
            })
            .to_vec(),
        columns: crate::SelectedColumns::All,
        condition: crate::RowCondition::Tested(condition.into()),
        count: crate::CountMark::Unmarked,
        probe,
    })
}

#[test]
fn projected_file_and_span_reads_preserve_duplicate_drivers_and_exact_endpoints() {
    use crate::{PlanInput, TreeInput, test_worker as builder};
    use ryo_tree::TreeWrite as _;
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
        crate::PlanExpression::And(crate::ExpressionPair {
            left: Box::new(test_equal("requested_span", "span")),
            right: Box::new(test_equal("requested_file", "file")),
        }),
        crate::ProbeMark::Unmarked,
    );
    let physical = TreeInput {
        catalog: ryo_relations::Relation::SyntaxTree,
        form: TreeForm::Elements,
        relation: 1.into(),
        slot: 0.into(),
        columns: &spans,
    };
    for (source, input_count) in [
        (PlanInput::Tree(physical), 7),
        (PlanInput::Supplied(1.into()), 8),
    ] {
        let recorder = instrumentation::recording::Recorder::default();
        let mut work = builder::restore_graph(
            &[(&call, &[PlanInput::Supplied(0.into()), source])],
            &[driver.clone(), projected.clone()],
            vec![table.clone(), fallback.clone()],
            recorder.clone(),
        )
        .expect("declared tree projection");
        let mut writer = ryo_tree::tree_write::service::writer(&mut work.input.tree, 1.into());
        writer.enter_node(0.into(), 0.into(), 0.into());
        writer.token(0.into(), 0.into(), 0.into(), 1.into());
        writer.token(0.into(), 0.into(), 0.into(), 2.into());
        writer.leave_node(3.into());
        let _tree = ryo_tree::tree_write::service::finished(&mut writer);
        work.input.extent = crate::NativeExtent::Whole;
        let crate::NodeTable::Materialized(answer) =
            crate::test_dispatch::execute_with_driver_cursors(work).expect("joined")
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
    physical: &[ryo_table::ColumnNumber],
    requests: (&str, &[&[u64]]),
    extent: crate::NativeExtent,
    repeat: bool,
    probe: crate::ProbeMark,
) -> Result<Vec<Vec<u64>>, crate::OperatorFault> {
    use crate::{PlanInput, TreeInput, test_worker as builder};
    use ryo_tree::{EmbeddedMapping, EmbeddedText, TreeWrite as _};
    let (key, wanted) = requests;
    let driver = shape(&[("wanted", CellKind::Node)]);
    let condition = if repeat {
        crate::PlanExpression::And(crate::ExpressionPair {
            left: Box::new(test_equal("wanted", key)),
            right: Box::new(test_equal("wanted", key)),
        })
    } else {
        test_equal("wanted", key)
    };
    let call = native_select(condition, probe);
    let source = PlanInput::Tree(TreeInput {
        catalog: if form == TreeForm::Edges {
            ryo_relations::Relation::SyntaxChild
        } else {
            ryo_relations::Relation::SyntaxTree
        },
        form,
        relation: 1.into(),
        slot: 0.into(),
        columns: physical,
    });
    let driving = TestTable::from_rows(&driver, wanted);
    let mut work = builder::restore_graph(
        &[(&call, &[PlanInput::Supplied(0.into()), source])],
        &[driver, projected.clone()],
        vec![driving],
        instrumentation::Off,
    )?;
    let mut writer = ryo_tree::tree_write::service::writer(&mut work.input.tree, 2.into());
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
    let _completed = ryo_tree::tree_write::service::finished(&mut writer);
    work.input.extent = extent;
    work.input.text_policy = vec![
        crate::TextCarriage::Omitted,
        crate::TextCarriage::Omitted,
        crate::TextCarriage::Carries,
    ];
    match builder::execute(&mut work)? {
        crate::NodeTable::Materialized(result) => Ok(result.rows_as_words()),
        crate::NodeTable::Empty => Ok(Vec::new()),
        crate::NodeTable::Absent => panic!("requested result was absent"),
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
            crate::NativeExtent::Own,
            "parent",
            vec![vec![0, 1, 0], vec![0, 1, 0]],
        ),
        (
            crate::NativeExtent::Whole,
            "parent",
            vec![
                vec![0, 1, 0],
                vec![0, 2, 0],
                vec![0, 1, 0],
                vec![0, 2, 0],
                vec![2, 3, 2],
            ],
        ),
        (crate::NativeExtent::Own, "child", vec![vec![1, 1, 0]]),
        (
            crate::NativeExtent::Whole,
            "child",
            vec![vec![2, 2, 0], vec![1, 1, 0]],
        ),
    ] {
        for mark in [
            crate::ProbeMark::Unmarked,
            crate::ProbeMark::Probed(1.into()),
        ] {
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
            if matches!(mark, crate::ProbeMark::Unmarked) {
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
        ([0.into(), 9.into()], crate::OperatorFault::ShapeMismatch),
        ([0.into(), 1.into()], crate::OperatorFault::Unbound),
    ] {
        for repeat in [false, true] {
            let result = native_join(
                TreeForm::Elements,
                &projected,
                &columns,
                ("id", &[&[99]]),
                crate::NativeExtent::Whole,
                repeat,
                crate::ProbeMark::Unmarked,
            );
            assert_eq!(result, Err(fault.clone()));
        }
    }
}

#[test]
fn decoded_spelling_ids_intern_only_matched_tree_rows() -> Result<(), crate::OperatorFault> {
    use crate::{PlanInput, TreeInput, test_worker as builder};
    use ryo_symbols::Lookup as _;
    use ryo_tree::{EmbeddedMapping, EmbeddedText, TreeWrite as _};

    let driver = shape(&[("wanted", CellKind::Node)]);
    let projected = shape(&[("id", CellKind::Node), ("text", CellKind::Symbol)]);
    let physical = [0.into(), 2.into()];
    let call = native_select(test_equal("wanted", "id"), crate::ProbeMark::Unmarked);
    let source = PlanInput::Tree(TreeInput {
        catalog: ryo_relations::Relation::SyntaxTree,
        form: TreeForm::Elements,
        relation: 1.into(),
        slot: 0.into(),
        columns: &physical,
    });
    let recorder = instrumentation::recording::Recorder::default();
    let mut work = builder::restore_graph(
        &[(&call, &[PlanInput::Supplied(0.into()), source])],
        &[driver.clone(), projected],
        vec![TestTable::from_rows(&driver, &[&[3]])],
        recorder.clone(),
    )?;
    let mut writer = ryo_tree::tree_write::service::writer(&mut work.input.tree, 2.into());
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
    let _completed = ryo_tree::tree_write::service::finished(&mut writer);
    work.input.extent = crate::NativeExtent::Whole;
    work.input.text_policy = vec![
        crate::TextCarriage::Omitted,
        crate::TextCarriage::Omitted,
        crate::TextCarriage::Carries,
    ];
    let crate::NodeTable::Materialized(result) = builder::execute(&mut work)? else {
        panic!("expected matched text row");
    };
    let rows = result.rows_as_words();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][0], 3);
    assert_eq!(rows[0][1], 3);
    let sym = ryo_symbols::TextId::from(u32::try_from(rows[0][2]).expect("symbol id"));
    assert_eq!(
        <&[u8]>::from(work.context.dictionary.text(sym)),
        b"selected",
        "matched row must carry exact decoded text"
    );
    assert_eq!(
        work.context.dictionary.find(b"discarded".as_slice().into()),
        ryo_symbols::TextLookup::Missing,
        "unmatched tree token must NOT be interned by native_keyed"
    );
    let snap = recorder.snapshot().expect("recorded");
    let pts = &snap.threads[&std::thread::current().id()].points;
    // 1 driving row + 1 matched partner row = 2 (not 1 + 4 full tree rows!).
    assert_eq!(pts["operators.kernel.select"].counts["rows_in"], 2);
    Ok(())
}

#[test]
fn native_kind_bucket_scan_reads_only_matching_elements() {
    use crate::{PlanInput, TreeInput, test_worker as builder};
    use ryo_symbols::Intern as _;
    use ryo_tree::TreeWrite as _;

    let elem_shape = shape(&[("id", CellKind::Node), ("kind", CellKind::Symbol)]);
    let mut dict = ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
    let kind_words = ["root", "fn", "id", "call", "lit"]
        .iter()
        .map(|name| u64::from(u32::from(dict.intern(name.as_bytes().into()))))
        .collect::<Vec<_>>();
    let elem_call = crate::OperatorCall::Select(crate::SelectArguments {
        sources: vec![crate::SelectSource {
            step: 0.into(),
            alias: crate::SourceAlias::Unwritten,
        }],
        columns: crate::SelectedColumns::All,
        condition: crate::RowCondition::Tested(
            crate::PlanExpression::In(crate::ExpressionPair {
                left: Box::new(crate::PlanExpression::Column(crate::ExpressionColumn {
                    column: "kind".to_owned().into(),
                    alias: crate::SourceAlias::Unwritten,
                })),
                right: Box::new(crate::PlanExpression::List(vec![
                    crate::PlanExpression::Literal(crate::PlanConstant::Text(
                        "fn".to_owned().into(),
                    )),
                    crate::PlanExpression::Literal(crate::PlanConstant::Text(
                        "call".to_owned().into(),
                    )),
                ])),
            })
            .into(),
        ),
        count: crate::CountMark::Unmarked,
        probe: crate::ProbeMark::Unmarked,
    });
    let elem_cols = [0.into(), 1.into()];
    let recorder = instrumentation::recording::Recorder::default();
    let mut work = builder::using_dictionary(
        &[(
            &elem_call,
            &[PlanInput::Tree(TreeInput {
                catalog: ryo_relations::Relation::SyntaxTree,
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
    work.input.extent = crate::NativeExtent::Whole;
    let mut writer = ryo_tree::tree_write::service::writer(&mut work.input.tree, 6.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.enter_node(1.into(), 1.into(), 0.into());
    writer.token(2.into(), 2.into(), 0.into(), 1.into());
    writer.leave_node(1.into());
    writer.enter_node(3.into(), 1.into(), 1.into());
    writer.token(2.into(), 0.into(), 1.into(), 2.into());
    writer.token(4.into(), 0.into(), 2.into(), 3.into());
    writer.leave_node(3.into());
    writer.leave_node(3.into());
    let _done = ryo_tree::tree_write::service::finished(&mut writer);

    let crate::NodeTable::Materialized(result) =
        builder::execute(&mut work).expect("bucket elem select runs")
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
    use crate::{PlanInput, TreeInput, test_worker as builder};
    use ryo_symbols::Intern as _;
    use ryo_tree::TreeWrite as _;

    let edge_shape = shape(&[
        ("parent", CellKind::Node),
        ("child", CellKind::Node),
        ("field", CellKind::Symbol),
    ]);
    let mut dict = ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
    let field_words = ["", "body", "name"]
        .iter()
        .map(|name| u64::from(u32::from(dict.intern(name.as_bytes().into()))))
        .collect::<Vec<_>>();
    let edge_call = crate::OperatorCall::Select(crate::SelectArguments {
        sources: vec![crate::SelectSource {
            step: 0.into(),
            alias: crate::SourceAlias::Unwritten,
        }],
        columns: crate::SelectedColumns::All,
        condition: crate::RowCondition::Tested(
            crate::PlanExpression::Compare(crate::RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(crate::PlanExpression::Column(crate::ExpressionColumn {
                    column: "field".to_owned().into(),
                    alias: crate::SourceAlias::Unwritten,
                })),
                right: Box::new(crate::PlanExpression::Literal(crate::PlanConstant::Text(
                    "name".to_owned().into(),
                ))),
            })
            .into(),
        ),
        count: crate::CountMark::Unmarked,
        probe: crate::ProbeMark::Unmarked,
    });
    let edge_cols = [0.into(), 1.into(), 3.into()];
    let recorder = instrumentation::recording::Recorder::default();
    let mut work = builder::using_dictionary(
        &[(
            &edge_call,
            &[PlanInput::Tree(TreeInput {
                catalog: ryo_relations::Relation::SyntaxChild,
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
    work.input.extent = crate::NativeExtent::Whole;
    let mut writer = ryo_tree::tree_write::service::writer(&mut work.input.tree, 6.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.enter_node(1.into(), 1.into(), 0.into());
    writer.token(2.into(), 2.into(), 0.into(), 1.into());
    writer.leave_node(1.into());
    writer.enter_node(3.into(), 1.into(), 1.into());
    writer.token(2.into(), 0.into(), 1.into(), 2.into());
    writer.leave_node(2.into());
    writer.leave_node(2.into());
    let _done = ryo_tree::tree_write::service::finished(&mut writer);
    let crate::NodeTable::Materialized(edge_result) =
        builder::execute(&mut work).expect("bucket edge select runs")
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
    use crate::{PlanInput, TreeInput, test_worker as builder};
    use ryo_symbols::Intern as _;
    use ryo_tree::TreeWrite as _;

    let mut dict = ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
    let kind_words = ["root", "fn", "id"]
        .iter()
        .map(|name| u64::from(u32::from(dict.intern(name.as_bytes().into()))))
        .collect::<Vec<_>>();
    let driver_shape = shape(&[("wanted", CellKind::Node)]);
    let elem_shape = shape(&[("id", CellKind::Node), ("kind", CellKind::Symbol)]);
    let condition = crate::PlanExpression::And(crate::ExpressionPair {
        left: Box::new(crate::PlanExpression::Compare(crate::RowComparison {
            comparator: Comparator::Equal,
            left: Box::new(crate::PlanExpression::Column(crate::ExpressionColumn {
                column: "kind".to_owned().into(),
                alias: crate::SourceAlias::Unwritten,
            })),
            right: Box::new(crate::PlanExpression::Literal(crate::PlanConstant::Text(
                "fn".to_owned().into(),
            ))),
        })),
        right: Box::new(test_equal("wanted", "id")),
    });
    let call = native_select(condition, crate::ProbeMark::Unmarked);
    let cols = [0.into(), 1.into()];
    let recorder = instrumentation::recording::Recorder::default();
    let mut work = builder::using_dictionary(
        &[(
            &call,
            &[
                PlanInput::Supplied(0.into()),
                PlanInput::Tree(TreeInput {
                    catalog: ryo_relations::Relation::SyntaxTree,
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
    work.input.extent = crate::NativeExtent::Whole;
    let mut writer = ryo_tree::tree_write::service::writer(&mut work.input.tree, 4.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.token(2.into(), 0.into(), 0.into(), 1.into());
    writer.leave_node(1.into());
    writer.enter_node(1.into(), 0.into(), 1.into());
    writer.leave_node(2.into());
    writer.leave_node(2.into());
    let _done = ryo_tree::tree_write::service::finished(&mut writer);

    let crate::NodeTable::Materialized(result) =
        builder::execute(&mut work).expect("native keyed with kind runs")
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
    use crate::{PlanInput, TreeInput, test_worker as builder};
    use ryo_symbols::Intern as _;
    use ryo_tree::TreeWrite as _;

    let elem_shape = shape(&[("id", CellKind::Node), ("kind", CellKind::Symbol)]);
    let mut dict = ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
    let kind_words = ["root", "fn", "id", "call", "lit"]
        .iter()
        .map(|name| u64::from(u32::from(dict.intern(name.as_bytes().into()))))
        .collect::<Vec<_>>();

    let eq_kind = |name: &str| {
        crate::PlanExpression::Compare(crate::RowComparison {
            comparator: Comparator::Equal,
            left: Box::new(crate::PlanExpression::Column(crate::ExpressionColumn {
                column: "kind".to_owned().into(),
                alias: crate::SourceAlias::Unwritten,
            })),
            right: Box::new(crate::PlanExpression::Literal(crate::PlanConstant::Text(
                name.to_owned().into(),
            ))),
        })
    };
    let base_call = crate::OperatorCall::Base(0.into());
    let select_call = crate::OperatorCall::Select(crate::SelectArguments {
        sources: vec![crate::SelectSource {
            step: 0.into(),
            alias: crate::SourceAlias::Unwritten,
        }],
        columns: crate::SelectedColumns::All,
        condition: crate::RowCondition::Tested(
            crate::PlanExpression::Or(crate::ExpressionPair {
                left: Box::new(eq_kind("fn")),
                right: Box::new(eq_kind("call")),
            })
            .into(),
        ),
        count: crate::CountMark::Unmarked,
        probe: crate::ProbeMark::Unmarked,
    });
    let elem_cols = [0.into(), 1.into()];
    let recorder = instrumentation::recording::Recorder::default();
    let mut work = builder::using_dictionary(
        &[
            (
                &base_call,
                &[PlanInput::Tree(TreeInput {
                    catalog: ryo_relations::Relation::SyntaxTree,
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
    work.input.extent = crate::NativeExtent::Whole;
    let mut writer = ryo_tree::tree_write::service::writer(&mut work.input.tree, 6.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.enter_node(1.into(), 1.into(), 0.into());
    writer.token(2.into(), 2.into(), 0.into(), 1.into());
    writer.leave_node(1.into());
    writer.enter_node(3.into(), 1.into(), 1.into());
    writer.token(2.into(), 0.into(), 1.into(), 2.into());
    writer.token(4.into(), 0.into(), 2.into(), 3.into());
    writer.leave_node(3.into());
    writer.leave_node(3.into());
    let _done = ryo_tree::tree_write::service::finished(&mut writer);

    let crate::NodeTable::Materialized(result) =
        builder::execute(&mut work).expect("select over base runs")
    else {
        panic!("expected bucketed rows");
    };
    assert_eq!(
        result.rows_as_words(),
        vec![vec![1, kind_words[1]], vec![2, kind_words[3]]]
    );
    // Node 0 (Base) MUST NOT have been materialized!
    assert!(matches!(
        crate::run::service::rows(&work.worker, 0.into()),
        crate::NodeRows::Absent
    ));
    let snap = recorder.snapshot().expect("recorded");
    let pts = &snap.threads[&std::thread::current().id()].points;
    assert!(!pts.contains_key("operators.kernel.base"));
    assert_eq!(pts["operators.kernel.select"].counts["rows_in"], 2);
}

#[test]
fn base_wrapped_tree_partner_join_fires_without_materializing_base() {
    use crate::{PlanInput, TreeInput, test_worker as builder};
    use ryo_tree::TreeWrite as _;

    let driver_shape = shape(&[("wanted", CellKind::Node)]);
    let edge_shape = shape(&[("parent", CellKind::Node), ("child", CellKind::Node)]);
    let base_call = crate::OperatorCall::Base(1.into());
    let join_call = native_select(test_equal("wanted", "parent"), crate::ProbeMark::Unmarked);
    let edge_cols = [0.into(), 1.into()];
    let recorder = instrumentation::recording::Recorder::default();
    let mut work = builder::restore_graph(
        &[
            (
                &base_call,
                &[PlanInput::Tree(TreeInput {
                    catalog: ryo_relations::Relation::SyntaxChild,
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
    work.input.extent = crate::NativeExtent::Whole;
    let mut writer = ryo_tree::tree_write::service::writer(&mut work.input.tree, 6.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.token(2.into(), 0.into(), 0.into(), 1.into());
    writer.token(2.into(), 0.into(), 1.into(), 2.into());
    writer.leave_node(2.into());
    writer.token(2.into(), 0.into(), 2.into(), 3.into());
    writer.leave_node(3.into());
    let _done = ryo_tree::tree_write::service::finished(&mut writer);

    let crate::NodeTable::Materialized(result) =
        builder::execute(&mut work).expect("partner join over base runs")
    else {
        panic!("expected joined rows");
    };
    assert_eq!(result.rows_as_words(), vec![vec![1, 1, 2], vec![1, 1, 3]]);
    assert!(matches!(
        crate::run::service::rows(&work.worker, 0.into()),
        crate::NodeRows::Absent
    ));
    let snap = recorder.snapshot().expect("recorded");
    let pts = &snap.threads[&std::thread::current().id()].points;
    assert!(!pts.contains_key("operators.kernel.base"));
    // 1 driving row + 2 matched child rows = 3 (NOT 1 + 4 all edges!).
    assert_eq!(pts["operators.kernel.select"].counts["rows_in"], 3);
}

#[test]
fn folded_28_leaf_or_over_base_tree_triggers_select_bucket() {
    use crate::{PlanInput, TreeInput, test_worker as builder};
    use ryo_symbols::Intern as _;
    use ryo_tree::TreeWrite as _;

    let elem_shape = shape(&[("id", CellKind::Node), ("kind", CellKind::Symbol)]);
    let mut dict = ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
    let mut kind_words = Vec::with_capacity(30);
    for idx in 0..30_usize {
        kind_words.push(u64::from(u32::from(
            dict.intern(format!("kind_{idx}").as_bytes().into()),
        )));
    }
    let eq_kind = |idx: usize| {
        crate::PlanExpression::Compare(crate::RowComparison {
            comparator: Comparator::Equal,
            left: Box::new(crate::PlanExpression::Column(crate::ExpressionColumn {
                column: "kind".to_owned().into(),
                alias: crate::SourceAlias::Unwritten,
            })),
            right: Box::new(crate::PlanExpression::Literal(crate::PlanConstant::Text(
                format!("kind_{idx}").into(),
            ))),
        })
    };
    let mut cond = eq_kind(1);
    for idx in 2..=28 {
        cond = crate::PlanExpression::Or(crate::ExpressionPair {
            left: Box::new(cond),
            right: Box::new(eq_kind(idx)),
        });
    }
    let base_call = crate::OperatorCall::Base(0.into());
    let select_call = crate::OperatorCall::Select(crate::SelectArguments {
        sources: vec![crate::SelectSource {
            step: 0.into(),
            alias: crate::SourceAlias::Unwritten,
        }],
        columns: crate::SelectedColumns::All,
        condition: crate::RowCondition::Tested(cond.into()),
        count: crate::CountMark::Unmarked,
        probe: crate::ProbeMark::Unmarked,
    });
    let elem_cols = [0.into(), 1.into()];
    let recorder = instrumentation::recording::Recorder::default();
    let mut work = builder::using_dictionary(
        &[
            (
                &base_call,
                &[PlanInput::Tree(TreeInput {
                    catalog: ryo_relations::Relation::SyntaxTree,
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
    work.input.extent = crate::NativeExtent::Whole;
    let mut writer = ryo_tree::tree_write::service::writer(&mut work.input.tree, 5.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.token(5.into(), 0.into(), 0.into(), 1.into());
    writer.token(29.into(), 0.into(), 1.into(), 2.into());
    writer.token(28.into(), 0.into(), 2.into(), 3.into());
    writer.leave_node(3.into());
    let _done = ryo_tree::tree_write::service::finished(&mut writer);

    let crate::NodeTable::Materialized(result) =
        builder::execute(&mut work).expect("28-leaf Or select runs")
    else {
        panic!("expected bucketed rows");
    };
    assert_eq!(
        result.rows_as_words(),
        vec![vec![1, kind_words[5]], vec![3, kind_words[28]]]
    );
    assert!(matches!(
        crate::run::service::rows(&work.worker, 0.into()),
        crate::NodeRows::Absent
    ));
    let snap = recorder.snapshot().expect("recorded");
    let pts = &snap.threads[&std::thread::current().id()].points;
    assert!(!pts.contains_key("operators.kernel.base"));
    assert_eq!(pts["operators.kernel.select"].counts["rows_in"], 2);
}

#[test]
fn native_keyed_text_omitted_absent_and_invalid_span_fault_parity() {
    use crate::{PlanInput, TreeInput, test_worker as builder};
    use ryo_tree::TreeWrite as _;

    let driver = shape(&[("wanted", CellKind::Node)]);
    let projected = shape(&[("id", CellKind::Node), ("text", CellKind::Symbol)]);
    let physical = [0.into(), 2.into()];
    let call = native_select(test_equal("wanted", "id"), crate::ProbeMark::Unmarked);
    let source = PlanInput::Tree(TreeInput {
        catalog: ryo_relations::Relation::SyntaxTree,
        form: TreeForm::Elements,
        relation: 1.into(),
        slot: 0.into(),
        columns: &physical,
    });

    // Case 1: TextCarriage::Omitted produces empty symbol "" via native_keyed (parity with materialize).
    let mut work = builder::restore_graph(
        &[(&call, &[PlanInput::Supplied(0.into()), source])],
        &[driver.clone(), projected.clone()],
        vec![TestTable::from_rows(&driver, &[&[1]])],
        instrumentation::Off,
    )
    .expect("omitted text graph binds");
    let mut writer = ryo_tree::tree_write::service::writer(&mut work.input.tree, 2.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.token(1.into(), 0.into(), 0.into(), 2.into());
    writer.leave_node(2.into());
    let _done = ryo_tree::tree_write::service::finished(&mut writer);
    work.input.extent = crate::NativeExtent::Whole;
    work.input.text_policy = vec![crate::TextCarriage::Omitted, crate::TextCarriage::Omitted];
    work.context.bytes = b"ab".to_vec();
    let crate::NodeTable::Materialized(res) =
        builder::execute(&mut work).expect("omitted text runs")
    else {
        panic!("expected matched row");
    };
    let omitted_rows = res.rows_as_words();
    assert_eq!(omitted_rows.len(), 1);
    assert_eq!(omitted_rows[0][0], 1);
    assert_eq!(omitted_rows[0][1], 1);
    let sym = ryo_symbols::TextId::from(u32::try_from(omitted_rows[0][2]).expect("symbol id"));
    assert_eq!(
        <&[u8]>::from(ryo_symbols::Lookup::text(&work.context.dictionary, sym)),
        b""
    );

    // Case 2: Out-of-bounds span on an UNMATCHED Carries token still faults with InvalidSpan
    // (100% parity with full native::materialize!).
    let mut bad_work = builder::restore_graph(
        &[(&call, &[PlanInput::Supplied(0.into()), source])],
        &[driver.clone(), projected],
        vec![TestTable::from_rows(&driver, &[&[1]])],
        instrumentation::Off,
    )
    .expect("invalid span graph binds");
    let mut bad_writer = ryo_tree::tree_write::service::writer(&mut bad_work.input.tree, 3.into());
    bad_writer.enter_node(0.into(), 0.into(), 0.into());
    bad_writer.token(1.into(), 0.into(), 0.into(), 1.into());
    // Unmatched token with span [0, 99) out of bounds for 2-byte source!
    bad_writer.token(2.into(), 0.into(), 0.into(), 99.into());
    bad_writer.leave_node(99.into());
    let _bad_done = ryo_tree::tree_write::service::finished(&mut bad_writer);
    bad_work.input.extent = crate::NativeExtent::Whole;
    bad_work.input.text_policy = vec![
        crate::TextCarriage::Omitted,
        crate::TextCarriage::Carries,
        crate::TextCarriage::Carries,
    ];
    bad_work.context.bytes = b"ab".to_vec();
    let fault = builder::execute(&mut bad_work);
    assert!(
        matches!(fault, Err(crate::OperatorFault::InvalidSpan)),
        "expected InvalidSpan parity on unmatched bad span, got {fault:?}"
    );
}

#[test]
fn negative_kind_predicate_over_base_tree_uses_bucket_without_materializing_base() {
    use crate::{PlanInput, TreeInput, test_worker as builder};
    use ryo_symbols::Intern as _;
    use ryo_tree::TreeWrite as _;

    let elem_shape = shape(&[("id", CellKind::Node), ("kind", CellKind::Symbol)]);
    let mut dict = ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
    let kind_words = ["root", "whitespace", "comment", "fn"]
        .iter()
        .map(|name| u64::from(u32::from(dict.intern(name.as_bytes().into()))))
        .collect::<Vec<_>>();
    let neq_kind = |name: &str| {
        crate::PlanExpression::Compare(crate::RowComparison {
            comparator: Comparator::NotEqual,
            left: Box::new(crate::PlanExpression::Column(crate::ExpressionColumn {
                column: "kind".to_owned().into(),
                alias: crate::SourceAlias::Unwritten,
            })),
            right: Box::new(crate::PlanExpression::Literal(crate::PlanConstant::Text(
                name.to_owned().into(),
            ))),
        })
    };
    let base_call = crate::OperatorCall::Base(0.into());
    let select_call = crate::OperatorCall::Select(crate::SelectArguments {
        sources: vec![crate::SelectSource {
            step: 0.into(),
            alias: crate::SourceAlias::Unwritten,
        }],
        columns: crate::SelectedColumns::All,
        condition: crate::RowCondition::Tested(
            crate::PlanExpression::And(crate::ExpressionPair {
                left: Box::new(neq_kind("whitespace")),
                right: Box::new(neq_kind("comment")),
            })
            .into(),
        ),
        count: crate::CountMark::Unmarked,
        probe: crate::ProbeMark::Unmarked,
    });
    let elem_cols = [0.into(), 1.into()];
    let recorder = instrumentation::recording::Recorder::default();
    let mut work = builder::using_dictionary(
        &[
            (
                &base_call,
                &[PlanInput::Tree(TreeInput {
                    catalog: ryo_relations::Relation::SyntaxTree,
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
    .expect("negative kind select binds");
    work.input.grammar_kinds = TestTable::vocabulary(kind_words.iter().copied().map(Into::into));
    work.input.extent = crate::NativeExtent::Whole;
    let mut writer = ryo_tree::tree_write::service::writer(&mut work.input.tree, 5.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.token(1.into(), 0.into(), 0.into(), 1.into());
    writer.token(2.into(), 0.into(), 1.into(), 2.into());
    writer.token(3.into(), 0.into(), 2.into(), 3.into());
    writer.leave_node(3.into());
    let _done = ryo_tree::tree_write::service::finished(&mut writer);

    let crate::NodeTable::Materialized(result) =
        builder::execute(&mut work).expect("negative kind select runs")
    else {
        panic!("expected surviving rows");
    };
    assert_eq!(
        result.rows_as_words(),
        vec![vec![0, kind_words[0]], vec![3, kind_words[3]]]
    );
    let snap = recorder.snapshot().expect("recorded");
    let pts = &snap.threads[&std::thread::current().id()].points;
    assert!(
        !pts.contains_key("operators.kernel.base"),
        "negative kind bucket scan must skip Base materialization"
    );
}

//! Compare file-decided stops with the actual prepared worker execution.
use crate::test_tables::TestTable;
use crate::test_worker::{self as worker, Work};
use crate::{
    ExpressionColumn, NodeTable, OperatorCall, PlanConstant, PlanExpression, PlanInput,
    RowComparison, RowCondition, SelectArguments, SelectSource, SelectedColumns, SourceAlias,
    StopAnswer, Stops as _, StopsService, TreeForm, TreeInput,
};
use instrumentation::Off;
use ryo_table::{CellKind, Shape, ShapeColumn};

fn equals(column: &str, text: &str) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator: crate::Comparator::Equal,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Unwritten,
            column: column.to_owned().into(),
        })),
        right: Box::new(PlanExpression::Literal(PlanConstant::Text(
            text.to_owned().into(),
        ))),
    })
}

fn select(condition: PlanExpression) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            alias: SourceAlias::Unwritten,
            step: 0.into(),
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(condition.into()),
        count: crate::CountMark::Unmarked,
        probe: crate::ProbeMark::Unmarked,
    })
}

fn shape(names: &[(&str, CellKind)]) -> Shape {
    Shape::from(
        names
            .iter()
            .map(|(name, kind)| ShapeColumn {
                name: (*name).to_owned().into(),
                kind: *kind,
            })
            .collect::<Vec<_>>(),
    )
}

fn stop(work: &mut Work<Off>) -> StopAnswer {
    StopsService::new(Off).stopped(
        &work.plan,
        work.node,
        &mut work.worker,
        &mut work.input,
        &mut work.context,
    )
}

#[test]
fn stops_no_rows_leaf() {
    let schema = shape(&[("name", CellKind::Symbol)]);
    let table = TestTable::from_rows(&schema, &[]);
    let base = OperatorCall::Base(0.into());
    let mut work = worker::restore(
        &base,
        [PlanInput::Relation(0.into())],
        &[schema],
        vec![table],
        Off,
    )
    .unwrap();
    assert_eq!(stop(&mut work), StopAnswer::Empty);
    assert!(matches!(
        worker::execute(&mut work).unwrap(),
        NodeTable::Empty
    ));
    assert_eq!(
        u64::from(crate::run::service::counts(&work.worker).step_runs),
        0
    );
}

#[test]
fn stops_literal_absent_leaf() {
    let schema = shape(&[("name", CellKind::Symbol)]);
    let source = TestTable::from_rows(&schema, &[&[48]]);
    let call = select(equals("name", "field"));
    let mut work = worker::restore(
        &call,
        [PlanInput::Relation(0.into())],
        &[schema],
        vec![source],
        Off,
    )
    .unwrap();
    work.input.fail_next_fill = true;
    assert_eq!(stop(&mut work), StopAnswer::Proceed);
    assert!(matches!(
        worker::execute(&mut work).unwrap(),
        NodeTable::Empty
    ));
    assert_eq!(
        u64::from(crate::run::service::counts(&work.worker).step_runs),
        1
    );
    crate::run::service::ended(&mut work.worker);
    assert_eq!(stop(&mut work), StopAnswer::Empty);
}

#[test]
fn file_path_mismatch_stops_only_the_open_file() {
    let schema = shape(&[("file", CellKind::File)]);
    let source = TestTable::from_rows(&schema, &[&[17]]);
    for (path, expected) in [
        ("other/file.py", StopAnswer::Empty),
        ("django/input.py", StopAnswer::Proceed),
    ] {
        let mut work = worker::restore(
            &select(equals("file", path)),
            [PlanInput::Relation(0.into())],
            std::slice::from_ref(&schema),
            vec![source.clone()],
            Off,
        )
        .unwrap();
        assert_eq!(stop(&mut work), expected);
        work.input.closed = true;
        assert_eq!(stop(&mut work), StopAnswer::Proceed);
    }
}

#[test]
fn stops_kinds_absent() {
    use ryo_symbols::Intern as _;
    use ryo_tree::TreeWrite as _;
    let schema = shape(&[("kind", CellKind::Symbol)]);
    let source = TestTable::from_rows(&schema, &[&[0]]);
    let tree = TreeInput {
        relation: 0.into(),
        catalog: ryo_relations::Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[1.into()],
    };
    let mut work = worker::restore_graph(
        &[(&select(equals("kind", "Class")), &[PlanInput::Tree(tree)])],
        &[schema],
        vec![source],
        Off,
    )
    .unwrap();
    work.input.extent = crate::NativeExtent::Whole;
    let id = crate::Resources::symbols(&mut work.context).intern(b"Class".as_slice().into());
    work.input.grammar_kinds = TestTable::vocabulary([u64::from(u32::from(id)).into()]);
    assert_eq!(stop(&mut work), StopAnswer::Empty);
    let mut write = ryo_tree::tree_write::service::writer(&mut work.input.tree, 1.into());
    write.enter_node(0.into(), 0.into(), 0.into());
    write.leave_node(1.into());
    let _tree = ryo_tree::tree_write::service::finished(&mut write);
    crate::run::service::ended(&mut work.worker);
    assert_eq!(stop(&mut work), StopAnswer::Proceed);
}

#[test]
fn stops_leaf_order() {
    let schema = shape(&[("name", CellKind::Symbol), ("file", CellKind::File)]);
    let test = PlanExpression::And(crate::ExpressionPair {
        left: Box::new(equals("name", "field")),
        right: Box::new(equals("file", "elsewhere.py")),
    });
    let source = TestTable::from_rows(&schema, &[&[7, 0]]);
    let mut work = worker::restore(
        &select(test),
        [PlanInput::Relation(0.into())],
        &[schema],
        vec![source],
        Off,
    )
    .unwrap();
    work.input.fail_next_fill = true;
    assert_eq!(stop(&mut work), StopAnswer::Empty);
    assert!(
        work.input.fail_next_fill,
        "the path decided the node before its provider was asked"
    );
}

/// Reuse the same plan ordinal and physical file number with different file-only predicates.
#[test]
fn a_file_reads_only_the_tests_decided_for_it() {
    fn numeric(value: i64) -> PlanExpression {
        PlanExpression::Literal(crate::test_streams::number(value))
    }
    let shape = shape(&[("word", CellKind::Number)]);
    for (right, expected) in [(1, StopAnswer::Proceed), (2, StopAnswer::Empty)] {
        let mut worker = worker::restore(
            &select(PlanExpression::Compare(RowComparison {
                comparator: crate::Comparator::Equal,
                left: Box::new(numeric(1)),
                right: Box::new(numeric(right)),
            })),
            [PlanInput::Relation(0.into())],
            std::slice::from_ref(&shape),
            vec![TestTable::from_rows(&shape, &[&[77], &[88]])],
            Off,
        )
        .unwrap();
        worker.input.fail_next_fill = true;
        for _ in 0..2_u8 {
            assert_eq!(stop(&mut worker), expected);
            assert!(
                worker.input.fail_next_fill,
                "the file decision must precede every source row"
            );
        }
    }
}

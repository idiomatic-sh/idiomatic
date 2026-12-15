//! Compare native join answers and actual source reads on the original four-element file.
#![cfg(test)]
use crate::{
    NodeTable, OperatorCall, OperatorFault, PlanExpression, PlanInput, RowCondition, TreeForm,
    TreeInput,
    test_observed::{Observed, Supply},
    test_probes::hierarchy,
    test_streams::{all_selected, column, join, literal, node, output},
    test_tables::TestTable,
    test_worker,
};
use instrumentation::Off;
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ShapeColumn},
};

fn shape(fields: &[(&str, CellKind)]) -> Shape {
    fields
        .iter()
        .map(|&(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .collect::<Vec<_>>()
        .into()
}
fn element_shape() -> Shape {
    shape(&[
        ("id", CellKind::Node),
        ("kind", CellKind::Symbol),
        ("text", CellKind::Symbol),
        ("file", CellKind::File),
        ("span", CellKind::Span),
    ])
}
fn elements() -> PlanInput<'static> {
    PlanInput::Tree(TreeInput {
        catalog: ryo_relations::catalog::types::Relation::SyntaxTree,
        relation: 1.into(),
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[],
    })
}
fn open(
    work: &mut test_worker::Work<
        Off,
        impl ryo_tree::tree_read::interface::TreeReadServicePort,
        impl ryo_symbols::intern::interface::InternServicePort,
        impl ryo_operators::prefix::interface::PrefixServicePort,
    >,
) -> [u32; 4] {
    let ids = hierarchy(&mut work.input.tree);
    work.input.extent = crate::NativeExtent::Whole;
    work.input.grammar_kinds = TestTable::vocabulary([0.into(); 4]);
    work.input.text_policy = vec![
        crate::TextCarriage::Omitted,
        crate::TextCarriage::Omitted,
        crate::TextCarriage::Carries,
        crate::TextCarriage::Omitted,
    ];
    work.context.bytes = b"abcd".to_vec();
    ids
}
fn equal_keys(left: &str, right: &str) -> PlanExpression {
    let OperatorCall::Select(select) = join(left, right, &[]) else {
        panic!("expected select")
    };
    let RowCondition::Tested(test) = select.condition else {
        panic!("expected equality")
    };
    crate::compare::service::expression(&test).clone()
}
#[test]
fn span_join_succeeds() -> Result<(), OperatorFault> {
    use crate::Run as _;
    let driver = shape(&[
        ("source_file", CellKind::File),
        ("source_span", CellKind::Span),
    ]);
    let spans = [(1_u64 << 32_u32) | 2, 2, (7_u64 << 32_u32) | 9].map(|span| [0, span]);
    let table = TestTable::from_rows(&driver, &spans.each_ref().map(<[_; 2]>::as_slice));
    for (label, keys) in [
        (
            "file_then_span_keys_find_covering_elements",
            [("source_file", "file"), ("source_span", "span")],
        ),
        (
            "span_then_file_keys_find_covering_elements",
            [("source_span", "span"), ("source_file", "file")],
        ),
    ] {
        let OperatorCall::Select(mut select) = join(keys[0].0, keys[0].1, &[("id", "r", "id")])
        else {
            panic!("expected select")
        };
        select.condition = RowCondition::Tested(
            PlanExpression::And(crate::ExpressionPair {
                left: Box::new(equal_keys(keys[0].0, keys[0].1)),
                right: Box::new(equal_keys(keys[1].0, keys[1].1)),
            })
            .into(),
        );
        let call = OperatorCall::Select(select);
        let mut work = test_worker::restore_graph(
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(Off),
            &[(&call, &[PlanInput::Relation(0.into()), elements()])],
            &[driver.clone(), element_shape()],
            vec![table.clone()],
            Off,
        )?;
        let ids = open(&mut work);
        let mut input = Observed {
            input: &mut work.input,
            reads: std::cell::RefCell::default(),
            fills: vec![],
            external: std::cell::Cell::default(),
            supply: Supply::All,
        };
        work.driver.run(
            &work.plan,
            work.node,
            &mut work.worker,
            &mut input,
            &mut work.context,
        )?;
        let NodeTable::Materialized(rows) = crate::run::service::table(&work.worker, work.node)
        else {
            return Err(OperatorFault::NotRun);
        };
        assert_eq!(*input.reads.borrow(), [0]);
        let kinds = crate::prepare::service::shape(&work.plan, work.node).as_ref();
        assert_eq!(kinds.len(), 1);
        assert_eq!(kinds[0].kind, CellKind::Node);
        let expected = [2_usize, 3, 0].map(|at| vec![u64::from(ids[at])]).to_vec();
        crate::cases::check(
            "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/span_join/test.rs",
            label,
            &expected,
            &rows.rows_as_words(),
        );
    }
    Ok(())
}
#[test]
fn tree_join_succeeds() -> Result<(), OperatorFault> {
    let OperatorCall::Select(mut select) = all_selected() else {
        panic!("expected select")
    };
    select.condition = RowCondition::Tested(
        PlanExpression::Compare(crate::RowComparison {
            comparator: crate::Comparator::NotEqual,
            left: Box::new(column("text")),
            right: Box::new(literal("")),
        })
        .into(),
    );
    select.columns = crate::SelectedColumns::Items(
        vec![crate::SelectItem {
            name: "token_id".to_owned().into(),
            value: column("id"),
        }]
        .into(),
    );
    let tokens = OperatorCall::Select(select);
    let mut results = vec![];
    for (left, right, first, second, tree_side) in [
        (node(0), elements(), "token_id", "id", "r"),
        (elements(), node(0), "id", "token_id", "l"),
    ] {
        let joined = join(
            first,
            second,
            &[("id", tree_side, "id"), ("text", tree_side, "text")],
        );
        let mut work = test_worker::restore_graph(
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(Off),
            &[(&tokens, &[elements()]), (&joined, &[left, right])],
            &[element_shape(), element_shape()],
            vec![],
            Off,
        )?;
        let ids = open(&mut work);
        let rows = output(&mut work, 1)?;
        let expected = vec![
            (u64::from(ids[1]), b"a".to_vec()),
            (u64::from(ids[3]), b"b".to_vec()),
        ];
        let decoded = rows
            .iter()
            .map(|row| (row[0], crate::test_streams::text(&mut work, row[1])))
            .collect::<Vec<_>>();
        assert_eq!(decoded, expected);
        results.push(decoded);
    }
    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/tree_join/test.rs",
        "a_tree_joins_as_many_rows_on_either_side",
        &results[0],
        &results[1],
    );
    Ok(())
}

//! Unit tests for `SymbolSet` bitmask lookup and physical column projection mapping.

use super::service::{physical_column, symbol_set_contains};
use crate::compare::types::{BitMask, BlockIndex, LiteralWord, SymbolSet, WordBlock};
use ryo_table::table::{schema::ColumnNumber, types::CellWord};
use ryo_tree::tree_read::types::Presence;

#[test]
fn symbol_set_contains_handles_linear_and_binary_search_paths() {
    let words: Vec<LiteralWord> = [1_u64, 65, 130, 260, 520, 1024]
        .into_iter()
        .map(LiteralWord)
        .collect();
    let blocks: Vec<WordBlock> = words
        .iter()
        .map(|word| WordBlock {
            block: BlockIndex(word.0 / 64_u64),
            bits: BitMask(1_u64 << (word.0 % 64_u64)),
        })
        .collect();
    let set = SymbolSet {
        words: words.into(),
        blocks: blocks.into(),
    };
    assert_eq!(
        symbol_set_contains(&set, CellWord::from(1_u64)),
        Presence::Present
    );
    assert_eq!(
        symbol_set_contains(&set, CellWord::from(1024_u64)),
        Presence::Present
    );
    assert_eq!(
        symbol_set_contains(&set, CellWord::from(2_u64)),
        Presence::Absent
    );
    assert_eq!(
        symbol_set_contains(&set, CellWord::from(9999_u64)),
        Presence::Absent
    );
}

#[test]
fn physical_column_maps_projected_and_identity_columns() {
    assert_eq!(
        physical_column(&[], ColumnNumber::from(3_u32)),
        Some(ColumnNumber::from(3_u32))
    );
    let projected = [ColumnNumber::from(1_u32), ColumnNumber::from(3_u32)];
    assert_eq!(
        physical_column(&projected, ColumnNumber::from(1_u32)),
        Some(ColumnNumber::from(3_u32))
    );
    assert_eq!(physical_column(&projected, ColumnNumber::from(2_u32)), None);
}

#[test]
fn excludes_kinds_records_one_decision_for_the_entire_predicate() {
    use super::interface::SetsServicePort as _;
    use crate::compare::types::Scalar;
    use crate::test_tables::TestTable;
    use crate::{
        Comparator, NativeExtent, OperatorCall, PlanInput, StopAnswer, TreeForm, TreeInput,
    };
    use ryo_table::table::types::CellKind;
    use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
    let source = PlanInput::Tree(TreeInput {
        catalog: ryo_relations::catalog::types::Relation::SyntaxTree,
        form: TreeForm::Elements,
        relation: 0.into(),
        slot: 0.into(),
        columns: &[],
    });
    let mut work = crate::test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        &[(&OperatorCall::Base(0.into()), &[source])],
        &[crate::test_dispatch::numeric_shape(2)],
        Vec::new(),
        instrumentation::Off,
    )
    .unwrap();
    {
        let tree = work.input.tree.writer(1.into());
        tree.enter_node(0.into(), 0.into(), 0.into());
        tree.leave_node(1.into());
        let _root = tree.finished();
    }
    work.input.grammar_kinds = TestTable::vocabulary([7.into()]);
    work.input.extent = NativeExtent::Whole;
    let kit = instrumentation::recording::Recorder::default();
    let stops = crate::StopsService::new(
        crate::FunctionItems::all(),
        crate::builder::prefix(kit.clone(), &crate::builder::empty_tree()),
        kit.clone(),
    );
    let node = crate::prepare::service::bound_node(&work.plan, work.node);
    let kind = |word: u64| {
        Box::new(Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Symbol)),
            Box::new(Scalar::Value(CellKind::Symbol, word.into())),
        ))
    };
    let evaluate = |test: &Scalar, inputs: &crate::test_worker::Inputs<_>| {
        stops.excludes_kinds(&work.plan, &work.worker, node, inputs, test)
    };
    assert_eq!(
        evaluate(&Scalar::Or(kind(8), kind(7)), &work.input),
        StopAnswer::Proceed
    );
    assert_eq!(
        evaluate(&Scalar::And(kind(7), kind(8)), &work.input),
        StopAnswer::Empty
    );
    assert_eq!(
        evaluate(&Scalar::Or(kind(8), kind(9)), &work.input),
        StopAnswer::Empty
    );
    work.input.grammar_kinds = TestTable::vocabulary([]);
    assert_eq!(evaluate(&kind(8), &work.input), StopAnswer::Proceed);
    work.input.extent = NativeExtent::Filled;
    work.input.grammar_kinds = TestTable::vocabulary([7.into()]);
    assert_eq!(evaluate(&kind(8), &work.input), StopAnswer::Proceed);
    let snapshot = kit.snapshot().expect("each decision closes");
    let measured = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::stops::concepts::sets::service::excludes_kinds"];
    assert_eq!(measured.calls, 5);
    assert_eq!(measured.outcomes["Proceed"], 3);
    assert_eq!(measured.outcomes["Empty"], 2);
}

use ryo_tree::tree_read::interface::TreeReadServicePort as _;

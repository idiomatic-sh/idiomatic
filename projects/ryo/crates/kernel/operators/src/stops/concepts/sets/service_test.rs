//! Unit tests for `SymbolSet` bitmask lookup and physical column projection mapping.
use super::interface::SetsServicePort;
use super::schema::Projection;
use crate::compare::schema::MembershipHit;
use crate::compare::types::{
    BitMask, BlockIndex, LiteralWord, Membership, Scalar, SymbolSet, SymbolSetBlock,
};
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::run::interface::RunServicePort as _;
use crate::test_tables::TestTable;
use crate::{
    compare::types::Comparator, operator_catalog::types::OperatorCall, prepare::types::PlanInput,
    prepare::types::TreeForm, prepare::types::TreeInput, run::types::NativeExtent,
    stops::types::StopAnswer,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;

use std::ops::Index;

#[test]
fn symbol_set_contains_handles_linear_and_binary_search_paths() {
    let words: Vec<LiteralWord> = [1_u64, 65, 130, 260, 520, 1024]
        .into_iter()
        .map(LiteralWord)
        .collect();
    let blocks: Vec<SymbolSetBlock> = words
        .iter()
        .map(|word| SymbolSetBlock {
            block: BlockIndex(word.0 / 64_u64),
            bits: BitMask(1_u64 << (word.0 % 64_u64)),
        })
        .collect();
    let set = SymbolSet {
        words: words.into(),
        blocks: blocks.into(),
    };
    assert_eq!(
        MembershipHit::from((&set, CellWord::from(1_u64))),
        MembershipHit::Present
    );
    assert_eq!(
        MembershipHit::from((&set, CellWord::from(1024_u64))),
        MembershipHit::Present
    );
    assert_eq!(
        MembershipHit::from((&set, CellWord::from(2_u64))),
        MembershipHit::Absent
    );
    assert_eq!(
        MembershipHit::from((&set, CellWord::from(9999_u64))),
        MembershipHit::Absent
    );
}

#[test]
fn physical_column_maps_projected_and_identity_columns() {
    assert_eq!(
        Option::<ColumnNumber>::from(Projection(&[], ColumnNumber::from(3_u32))),
        Some(ColumnNumber::from(3_u32))
    );
    let projected = [ColumnNumber::from(1_u32), ColumnNumber::from(3_u32)];
    assert_eq!(
        Option::<ColumnNumber>::from(Projection(&projected, ColumnNumber::from(1_u32))),
        Some(ColumnNumber::from(3_u32))
    );
    assert_eq!(
        Option::<ColumnNumber>::from(Projection(&projected, ColumnNumber::from(2_u32))),
        None
    );
}

#[test]
fn excludes_kinds_records_one_decision_for_the_entire_predicate() {
    let source = PlanInput::Tree(TreeInput {
        catalog: Relation::SyntaxTree,
        form: TreeForm::Elements,
        relation: 0.into(),
        slot: 0.into(),
        columns: &[],
    });
    let mut work = crate::test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(&OperatorCall::Base(0.into()), &[source])],
        &[crate::test_dispatch::numeric_shape(2)],
        Vec::new(),
        Off,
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
    let kit = Recorder::default();
    let node = Index::index(work.plan.as_ref(), work.node);
    let buffers = work.worker.frame();
    check(
        &super::factory::new(&kit, buffers, &work.input),
        &work.plan,
        node,
    );
    work.input.grammar_kinds = TestTable::vocabulary([]);
    let missing = kind(8);
    assert_eq!(
        super::factory::new(&kit, buffers, &work.input).excludes_kinds(&work.plan, node, &missing),
        StopAnswer::Proceed
    );
    work.input.extent = NativeExtent::Filled;
    work.input.grammar_kinds = TestTable::vocabulary([7.into()]);
    assert_eq!(
        super::factory::new(&kit, buffers, &work.input).excludes_kinds(&work.plan, node, &missing),
        StopAnswer::Proceed
    );
    let snapshot = kit.snapshot().expect("each decision closes");
    let measured = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::stops::concepts::sets::service::excludes_kinds"];
    assert_eq!(measured.calls, 5);
    assert_eq!(measured.outcomes["Proceed"], 3);
    assert_eq!(measured.outcomes["Empty"], 2);
}

fn kind(word: u64) -> Scalar {
    Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Symbol)),
        Box::new(Scalar::Value(CellKind::Symbol, word.into())),
    )
}

fn check(service: &impl SetsServicePort, plan: &PreparedProgram, node: &BoundNode) {
    assert_eq!(
        service.excludes_kinds(
            plan,
            node,
            &Scalar::Or(Box::new(kind(8)), Box::new(kind(7)))
        ),
        StopAnswer::Proceed
    );
    assert_eq!(
        service.excludes_kinds(
            plan,
            node,
            &Scalar::And(Box::new(kind(7)), Box::new(kind(8)))
        ),
        StopAnswer::Empty
    );
    assert_eq!(
        service.excludes_kinds(
            plan,
            node,
            &Scalar::Or(Box::new(kind(8)), Box::new(kind(9)))
        ),
        StopAnswer::Empty
    );
    // A native element source is not an indexed field or a filled provider relation.
    assert_eq!(
        service.excludes_facts(plan, node, Some(&kind(8)), None),
        StopAnswer::Proceed
    );
    let empty = Scalar::Member(
        Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Symbol)),
        Vec::new(),
        Membership::Inside,
    );
    assert_eq!(
        service.excludes_facts(plan, node, Some(&empty), None),
        StopAnswer::Empty
    );
}

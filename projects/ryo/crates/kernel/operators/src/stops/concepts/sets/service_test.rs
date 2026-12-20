//! Unit tests for `SymbolSet` bitmask lookup.
use super::interface::SetsServicePort;
use crate::compare::schema::MembershipHit;
use crate::compare::types::{
    BitMask, BlockIndex, Function, LiteralWord, Membership, Scalar, SymbolSet, SymbolSetBlock,
};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::run::interface::RunServicePort as _;
use crate::run::service_test::Calls;
use crate::run::types::FileBuffers;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
use crate::scalar_selection::service_test::Remap;
use crate::stops::concepts::sets_binding::interface::SetsBindingServicePort;
use crate::test_tables::TestTable;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    compare::types::Comparator,
    operator_catalog::types::OperatorCall,
    prepare::types::PlanInput,
    prepare::types::TreeForm,
    prepare::types::TreeInput,
    run::types::NativeExtent,
    stops::types::{FactPredicate, StopAnswer},
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::lookup::types::TextLookup;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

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
fn excludes_kinds_records_one_decision_for_the_entire_predicate() {
    let kit = Recorder::default();
    check(&super::factory::new(kit.clone()));
    let snapshot = kit.snapshot().expect("each decision closes");
    let measured = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::stops::concepts::sets::service::excludes_kinds"];
    assert_eq!(measured.calls, 5);
    assert_eq!(measured.outcomes["Proceed"], 3);
    assert_eq!(measured.outcomes["Empty"], 2);
}

fn check(policy: &impl SetsBindingServicePort<Policy = Recorder>) {
    let point = "ryo_operators::stops::concepts::sets::service::excludes_kinds";
    assert_eq!(policy.probe_policy(), &Calls(point, 0));
    let source = PlanInput::Tree(TreeInput {
        catalog: Relation::SyntaxTree,
        form: TreeForm::Elements,
        relation: 0.into(),
        slot: 0.into(),
        columns: &[],
    });
    let mut work = crate::test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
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
    let node = Index::index(work.plan.as_ref(), work.node);
    let selections = Recorder::default();
    let functions = crate::scalar_selection::factory::new(selections.clone());
    let buffers = work.worker.frame();
    check_probe(
        &probe(policy, &functions, buffers, &work.input),
        &work.plan,
        node,
    );
    assert_eq!(
        selections,
        Calls("ryo_operators::scalar_selection::service::select", 0)
    );
    let remap = Remap(Function::StartsWith, Function::Matches);
    check_fact_order(
        &probe(policy, &remap, buffers, &work.input),
        &work.plan,
        node,
        StopAnswer::Proceed,
    );
    work.input.grammar_kinds = TestTable::vocabulary([]);
    let missing = kind(8);
    assert_eq!(
        probe(policy, &functions, buffers, &work.input).excludes_kinds(&work.plan, node, &missing),
        StopAnswer::Proceed
    );
    work.input.extent = NativeExtent::Filled;
    work.input.grammar_kinds = TestTable::vocabulary([7.into()]);
    assert_eq!(
        probe(policy, &functions, buffers, &work.input).excludes_kinds(&work.plan, node, &missing),
        StopAnswer::Proceed
    );
    assert_eq!(policy.probe_policy(), &Calls(point, 5));
    check_fill_boundaries(policy);
}

fn kind(word: u64) -> Scalar {
    Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Symbol)),
        Box::new(Scalar::Value(CellKind::Symbol, word.into())),
    )
}

fn check_probe(service: &impl SetsServicePort, plan: &PreparedProgram, node: &BoundNode) {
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
        service.excludes_facts(
            plan,
            node,
            FactPredicate::Select(&kind(8), TextLookup::Missing)
        ),
        StopAnswer::Proceed
    );
    check_fact_order(service, plan, node, StopAnswer::Empty);
}

fn check_fact_order(
    service: &impl SetsServicePort,
    plan: &PreparedProgram,
    node: &BoundNode,
    prefix: StopAnswer,
) {
    let empty = || {
        Scalar::Member(
            Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Symbol)),
            Vec::new(),
            Membership::Inside,
        )
    };
    let call = |function| {
        Scalar::Call(
            function,
            vec![
                Scalar::Column(0.into(), 2.into(), CellKind::Symbol),
                Scalar::Column(0.into(), 1.into(), CellKind::Symbol),
            ],
        )
    };
    let before_empty = |term| Scalar::And(Box::new(term), Box::new(empty()));
    let branch = Scalar::Or(Box::new(kind(7)), Box::new(call(Function::StartsWith)));
    for (test, expected) in [
        (before_empty(call(Function::Matches)), StopAnswer::Proceed),
        (before_empty(branch), prefix),
        (before_empty(call(Function::StartsWith)), prefix),
        (empty(), StopAnswer::Empty),
    ] {
        assert_eq!(
            service.excludes_facts(
                plan,
                node,
                FactPredicate::Select(&test, TextLookup::Missing)
            ),
            expected
        );
    }
}

fn probe<'a, B, S, P, F>(
    policy: &'a B,
    functions: &'a F,
    buffers: &'a FileBuffers<S>,
    inputs: &'a P,
) -> B::Probe<'a, S, P, F>
where
    B: SetsBindingServicePort,
    F: ScalarSelectionServicePort,
    S: WorkerTablesServicePort,
    P: PlanInputsServicePort<S>,
{
    B::Probe::from((policy.probe_policy(), functions, buffers, inputs))
}

/// A provider's table may only establish absence during the file in which
/// the worker filled it. Opening a probe must never initiate that fill.
fn check_fill_boundaries(policy: &impl SetsBindingServicePort) {
    let shape = crate::test_dispatch::numeric_shape(1);
    let functions = crate::scalar_selection::factory::new(Off);
    let empty = TestTable::from_rows(&shape, &[]);
    let present = TestTable::from_rows(&shape, &[&[73]]);
    let mut work = crate::test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &OperatorCall::Base(0.into()),
        [PlanInput::Relation(0.into())],
        &[shape],
        vec![empty.clone()],
        Off,
    )
    .expect("base fact source");
    for (table, expected) in [
        (empty.clone(), StopAnswer::Empty),
        (present, StopAnswer::Proceed),
        (empty, StopAnswer::Empty),
    ] {
        work.input.tables[0] = table;
        work.input.fail_next_fill = true;
        assert_eq!(
            probe(policy, &functions, work.worker.frame(), &work.input).excludes_facts(
                &work.plan,
                Index::index(work.plan.as_ref(), work.node),
                FactPredicate::Base,
            ),
            StopAnswer::Proceed
        );
        assert!(work.input.fail_next_fill);
        work.input.fail_next_fill = false;
        let _published = crate::test_worker::execute(&mut work).expect("demanded relation");
        assert_eq!(
            probe(policy, &functions, work.worker.frame(), &work.input).excludes_facts(
                &work.plan,
                Index::index(work.plan.as_ref(), work.node),
                FactPredicate::Base,
            ),
            expected
        );
        work.worker.ended();
    }
}

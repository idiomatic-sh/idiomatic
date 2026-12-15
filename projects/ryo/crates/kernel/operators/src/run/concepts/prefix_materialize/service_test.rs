//! Unit proofs for `run::concepts::prefix_materialize::service` suspension and empty guards.
#![cfg(test)]
use super::types::WriteSpec;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::plan_inputs::interface::PlanInputsServicePort as _;
use crate::prefix::interface::PrefixServicePort as _;
use crate::prefix::types::PrefixSuspendDepth;
use crate::prepare::concepts::prefix::types::{
    PrefixDedup, PrefixOutCol, PrefixPhysicalCol, PrefixReg, SyntaxPrefixProgram,
};
use crate::prepare::types::PlanInput;
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::prefix_materialize::interface::PrefixMaterializeServicePort as _;
use crate::run::concepts::prefix_materialize::types::HitColumns;
use crate::run::interface::RunServicePort as _;
use crate::run::types::FileBuffers;
use crate::run::types::NodeTable;
use crate::run::types::TextCarriage;
use crate::run::types::{FieldWords, NativeExtent};
use crate::steps::types::PlanNodeId;
use crate::test_tables::{Store, TestTable};
use crate::test_worker as builder;
use crate::test_worker::{Context, Inputs};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::Presence;
use std::collections::BTreeMap;

#[test]
fn try_materialize_returns_none_when_suspended_or_unbound() {
    let mut buffers = FileBuffers::from(Store::<false>::default());
    buffers.scratch.prefix_mut().suspended_depth = PrefixSuspendDepth(1);
    let program = PreparedProgram::default();
    let inputs = Inputs {
        tables: Vec::new(),
        hosted: Vec::new(),
        closed: false,
        file: 0.into(),
        fail_next_fill: false,
        tree: builder::empty_tree(),
        grammar_kinds: TestTable::vocabulary([]),
        grammar_fields: TestTable::vocabulary([]),
        text_policy: Vec::new(),
        extent: NativeExtent::Own,
    };
    let mut resources = Context {
        dictionaries: ryo_symbols::factory::new(Off),
        rendered: BTreeMap::new(),
        dictionary: ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default()),
        bytes: Vec::new(),
    };
    let owner = builder::prefix(Off, &inputs.tree);
    let answer = owner
        .try_materialize(
            &program,
            PlanNodeId::from(0_u32),
            &mut buffers,
            &inputs,
            &mut resources,
        )
        .expect("no fault");
    assert!(answer.is_none());
}

#[test]
fn write_hit_tuples_releases_partial_output_and_reports_the_original_fault() {
    let kit = Recorder::default();
    let mut work = builder::restore_graph(
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(
            &OperatorCall::Base(0.into()),
            &[PlanInput::Relation(0.into())],
        )],
        &[crate::test_dispatch::numeric_shape(1)],
        Vec::new(),
        Off,
    )
    .unwrap();
    {
        let tree = work.input.tree.writer(3.into());
        tree.enter_node(0.into(), 0.into(), 0.into());
        tree.token(1.into(), 0.into(), 0.into(), 1.into());
        tree.token(1.into(), 0.into(), 1.into(), 2.into());
        tree.leave_node(2.into());
        let _root = tree.finished();
    }
    work.input.text_policy = vec![TextCarriage::Omitted, TextCarriage::Carries];
    work.context.bytes = b"a".to_vec();
    let spec = WriteSpec {
        program: &SyntaxPrefixProgram::default(),
        node: work.node,
        shape: &crate::test_dispatch::numeric_shape(1),
        output: &[PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)],
        child_counts: &[],
        stride: 1.into(),
        dedup: PrefixDedup::None,
        validate_base_text: Presence::Present,
        extent: NativeExtent::Own,
        file: 0.into(),
    };
    let pass = crate::run::concepts::prefix_match::factory::new(
        kit.clone(),
        work.input.tree_reader().clone(),
    );
    let walk = crate::run::concepts::prefix_pattern_walk::factory::new(kit.clone(), pass.clone());
    let patterns =
        crate::run::concepts::prefix_pattern_eval::factory::new(kit.clone(), pass.clone(), walk);
    let owner = super::factory::new(kit.clone(), pass, patterns.clone());
    let columns = HitColumns {
        tree: work.input.tree(),
        kind_words: work.input.kind_words(),
        text_kinds: work.input.text_kinds(),
        field_words: match work.input.field_words() {
            FieldWords::Fixed(words) | FieldWords::File(words) => words,
        },
    };

    let positions = [1.into(), 2.into()];
    let mut write = |context: &mut Context<_>| {
        owner.write_hit_tuples(
            work.worker.frame_mut(),
            &columns,
            context,
            &spec,
            &positions,
        )
    };
    assert!(matches!(
        write(&mut work.context),
        Err(OperatorFault::InvalidSpan)
    ));
    work.context.bytes.push(b'b');
    let Ok(NodeTable::Materialized(table)) = write(&mut work.context) else {
        panic!("valid source must produce two rows")
    };
    assert_eq!(table.rows_as_words(), [vec![1], vec![2]]);
    let snapshot = kit
        .snapshot()
        .expect("writer spans close after both attempts");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::prefix_materialize::service::write_hit_tuples"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.outcomes["Failed"], 1);
    assert_eq!(point.outcomes["Succeeded"], 1);
}

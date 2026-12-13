//! Unit proofs for `run::concepts::prefix_materialize::service` suspension and empty guards.
#![cfg(test)]

use crate::prepare::types::{PlanNodeId, PreparedProgram};
use crate::run::concepts::prefix::types::PrefixSuspendDepth;
use crate::run::concepts::prefix_materialize::interface::PrefixTables as _;
use crate::run::service::open;
use crate::run::types::NativeExtent;
use crate::test_tables::{Store, TestTable};
use crate::test_worker as builder;
use ryo_symbols::{Dictionaries as _, DictionaryFactory};
use ryo_table::WorkerShare;
use ryo_tree::{FileTreeFactory, FileTrees as _};

#[test]
fn try_materialize_returns_none_when_suspended_or_unbound() {
    let store = Store::<false>::default();
    let mut buffers = open(&store, WorkerShare(1_usize.into()));
    buffers.as_mut().prefix_mut().suspended_depth = PrefixSuspendDepth(1);
    let program = PreparedProgram::default();
    let inputs = builder::Inputs {
        tables: Vec::new(),
        hosted: Vec::new(),
        closed: false,
        file: 0.into(),
        fail_next_fill: false,
        tree: FileTreeFactory::new(instrumentation::Off).empty(),
        grammar_kinds: TestTable::vocabulary([]),
        grammar_fields: TestTable::vocabulary([]),
        text_policy: Vec::new(),
        extent: NativeExtent::Own,
    };
    let mut resources = builder::Context {
        rendered: std::collections::BTreeMap::new(),
        dictionary: DictionaryFactory::new(instrumentation::Off)
            .layer(&ryo_symbols::FrozenDictionary::default()),
        bytes: Vec::new(),
    };
    let answer = crate::kernels::service::KernelsService::new(
        crate::compare::service::CompareService::new(instrumentation::Off),
        instrumentation::Off,
    )
    .materialize_prefix(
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
    use super::types::WriteSpec;
    use crate::prepare::concepts::prefix::types::{
        PrefixDedup, PrefixOutCol, PrefixPhysicalCol, PrefixReg, SyntaxPrefixProgram,
    };
    use crate::{NodeTable, OperatorFault, TextCarriage};
    use ryo_tree::{Presence, TreeWrite as _};
    let kit = instrumentation::recording::Recorder::default();
    let owner = builder::kernels(kit.clone());
    let mut work = builder::restore_graph(
        &[(
            &crate::OperatorCall::Base(0.into()),
            &[crate::PlanInput::Relation(0.into())],
        )],
        &[crate::test_dispatch::numeric_shape(1)],
        Vec::new(),
        instrumentation::Off,
    )
    .unwrap();
    {
        let mut tree = ryo_tree::tree_write::service::writer(&mut work.input.tree, 3.into());
        tree.enter_node(0.into(), 0.into(), 0.into());
        tree.token(1.into(), 0.into(), 0.into(), 1.into());
        tree.token(1.into(), 0.into(), 1.into(), 2.into());
        tree.leave_node(2.into());
        let _root = ryo_tree::tree_write::service::finished(&mut tree);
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
    let positions = [1.into(), 2.into()];
    let mut write = |context: &mut builder::Context| {
        owner.write_hit_tuples(&mut work.worker, &work.input, context, &spec, &positions)
    };
    assert!(matches!(
        write(&mut work.context),
        Err(OperatorFault::InvalidSpan)
    ));
    work.context.bytes.push(b'b');
    let Ok(NodeTable::Materialized(crate::run::types::TableHandle::Owned(table))) =
        write(&mut work.context)
    else {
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

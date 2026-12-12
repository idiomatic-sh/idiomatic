//! Unit proofs for `run::concepts::prefix_materialize::service` suspension and empty guards.
#![cfg(test)]

use crate::prepare::types::{PlanNodeId, PreparedProgram};
use crate::run::concepts::prefix::types::PrefixSuspendDepth;
use crate::run::concepts::prefix_materialize::interface::PrefixTables as _;
use crate::run::service::open;
use crate::run::types::NativeExtent;
use crate::test_tables::{Store, TestTable};
use crate::test_worker as builder;
use ryo_table::WorkerShare;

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
        tree: ryo_tree::FileTree::default(),
        grammar_kinds: TestTable::vocabulary([]),
        grammar_fields: TestTable::vocabulary([]),
        text_policy: Vec::new(),
        extent: NativeExtent::Own,
    };
    let mut resources = builder::Context {
        rendered: std::collections::BTreeMap::new(),
        dictionary: ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default()),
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

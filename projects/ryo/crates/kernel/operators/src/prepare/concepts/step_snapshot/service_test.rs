//! Unit proofs for [`super::service`] pool deduplication and glob boundary validation.

use super::interface::StepSnapshotServicePort;
use super::types::{PoolEncoder, RestoredPools};
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::prefix_snapshot::types::{GlobPoolId, RegexPoolId};
use crate::prepare::concepts::snapshot::types::{
    GlobByteOffset, GlobPoolEntry, InterpretedGlobSnapshot, PatternString, PreparedRestoreFault,
};
use crate::prepare::types::{
    BoundNode, Consumers, Gate, NodeProfile, RowFailure, StepScope, StepSummary, StopDeps,
    StopFlags, SubjectScope,
};
use crate::steps::types::RelationInput;
use ryo_table::table::types::Count;
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ColumnName, ShapeColumn},
};

/// One base relation with no upstream dependencies.
fn base_node(shape: &Shape) -> BoundNode {
    BoundNode {
        call: OperatorCall::Base(RelationInput::from(0_u32)),
        shape: shape.clone(),
        inputs: Vec::new(),
        sources: Vec::new(),
        scope: SubjectScope::AllRows,
        summary: StepSummary {
            gate: Gate::Always,
            fails: RowFailure::Never,
            columns: Box::new([]),
            tests: Box::new([]),
        },
        consumers: Consumers::Unused,
        consumer_count: Count::from(0_usize),
        producers: Vec::new(),
        source_shapes: Vec::new(),
        binding: None,
        fault: None,
        lifetime: StepScope::PerFile,
        profile: NodeProfile::default(),
        stop_flags: StopFlags(0_u8),
        stop_deps: StopDeps::None,
    }
}

#[test]
fn pool_encoder_deduplicates_shapes_and_regexes_and_validates_glob_bounds() {
    check(&super::factory::new(instrumentation::Off));
}

/// Validate shared references against explicit pool positions and malformed entries.
fn check(service: &impl StepSnapshotServicePort) {
    let mut pools = PoolEncoder::default();
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("id".to_owned()),
        kind: CellKind::Node,
    }]);
    let node = || base_node(&shape);
    assert_eq!(service.snapshot_nodes(&[node()], &mut pools).len(), 1);
    let snapshots = service.snapshot_nodes(&[node(), node()], &mut pools);
    assert_eq!(snapshots.len(), 2);
    assert_eq!(snapshots[0].shape_id, snapshots[1].shape_id);
    assert_eq!(pools.shapes.len(), 1_usize);

    let mut restored = RestoredPools {
        shapes: vec![shape],
        regexes: Vec::new(),
        globs: Vec::new(),
        calls: vec![OperatorCall::Base(RelationInput::from(0_u32))],
        symbol_sets: Vec::new(),
        node_count: Count::from(2_usize),
    };
    assert_eq!(
        service
            .restore_nodes(snapshots.clone(), &restored)
            .map(|nodes| nodes.len()),
        Ok(2)
    );
    restored.shapes.clear();
    assert_eq!(
        service
            .restore_nodes(snapshots, &restored)
            .map(|nodes| nodes.len()),
        Err(PreparedRestoreFault::InvalidPoolIndex)
    );

    let r0 = service.intern_regex(&mut pools, PatternString("^abc$".to_owned()));
    let r1 = service.intern_regex(&mut pools, PatternString("^abc$".to_owned()));
    assert_eq!(r0, r1);
    assert_eq!(pools.regexes.len(), 1_usize);

    assert_eq!(
        service.intern_regex(&mut pools, PatternString("^def$".to_owned())),
        RegexPoolId(1)
    );
    assert_eq!(
        service
            .compile_regex(&PatternString("^abc$".to_owned()))
            .map(|regex| regex.is_match(b"abc")),
        Ok(true)
    );
    assert_eq!(
        service
            .compile_regex(&PatternString("[".to_owned()))
            .map(|regex| regex.is_match(b"abc")),
        Err(PreparedRestoreFault::InvalidPatternCompilation)
    );

    let entry = GlobPoolEntry {
        compiled_patterns: vec![PatternString("^.*\\.rs$".to_owned())],
        interpreted: vec![InterpretedGlobSnapshot {
            glob_pattern: PatternString("src/a*.rs".to_owned()),
            required_start: GlobByteOffset(0_u32),
            required_end: GlobByteOffset(4_u32),
        }],
    };
    let valid = service.compile_glob_entry(entry.clone());
    let compiled = valid.expect("valid glob compiles");
    assert_eq!(compiled.interpreted.len(), 1_usize);
    assert!(compiled.compiled.is_match(b"lib.rs"));
    assert!(!compiled.compiled.is_match(b"lib.rs.txt"));

    assert_eq!(service.intern_glob(&mut pools, &compiled), GlobPoolId(0));
    assert_eq!(service.intern_glob(&mut pools, &compiled), GlobPoolId(0));
    assert_eq!(pools.globs, [entry]);

    let bad = GlobPoolEntry {
        compiled_patterns: Vec::new(),
        interpreted: vec![InterpretedGlobSnapshot {
            glob_pattern: PatternString("αβ".to_owned()),
            required_start: GlobByteOffset(1_u32),
            required_end: GlobByteOffset(2_u32),
        }],
    };
    assert_eq!(
        service.compile_glob_entry(bad).unwrap_err(),
        PreparedRestoreFault::InvalidGlobBounds
    );
}

#[test]
fn snapshot_nodes_keeps_an_empty_program_free_of_pool_entries() {
    let kit = instrumentation::recording::Recorder::default();
    let owner = super::factory::new(kit.clone());
    let mut pools = PoolEncoder::default();
    assert_eq!(owner.snapshot_nodes(&[], &mut pools).len(), 0);
    assert_eq!(pools.calls.len(), 0);
    assert_eq!(pools.shapes.len(), 0);
    let recorded = kit.snapshot().unwrap();
    let points = &recorded.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_operators::prepare::concepts::step_snapshot::service::snapshot_nodes"].calls,
        1
    );
}

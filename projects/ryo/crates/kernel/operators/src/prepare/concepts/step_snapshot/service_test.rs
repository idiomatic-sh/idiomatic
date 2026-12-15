//! Unit proofs for [`super::service`] pool deduplication and glob boundary validation.

use super::interface::StepSnapshots as _;
use super::service::StepSnapshotService;
use super::types::PoolEncoder;
use crate::prepare::concepts::snapshot::types::{
    GlobByteOffset, GlobPoolEntry, InterpretedGlobSnapshot, PatternString, PreparedRestoreFault,
};
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ColumnName, ShapeColumn},
};

#[test]
fn pool_encoder_deduplicates_shapes_and_regexes_and_validates_glob_bounds() {
    let mut pools = PoolEncoder::default();
    let service = StepSnapshotService::new(instrumentation::Off);
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("id".to_owned()),
        kind: CellKind::Node,
    }]);
    let s0 = super::service::intern_shape(&mut pools, &shape);
    let s1 = super::service::intern_shape(&mut pools, &shape);
    assert_eq!(s0, s1);
    assert_eq!(pools.shapes.len(), 1_usize);

    let r0 = service.intern_regex(&mut pools, PatternString("^abc$".to_owned()));
    let r1 = service.intern_regex(&mut pools, PatternString("^abc$".to_owned()));
    assert_eq!(r0, r1);
    assert_eq!(pools.regexes.len(), 1_usize);

    let valid = service.compile_glob_entry(GlobPoolEntry {
        compiled_patterns: vec![PatternString("^.*\\.rs$".to_owned())],
        interpreted: vec![InterpretedGlobSnapshot {
            glob_pattern: PatternString("src/a*.rs".to_owned()),
            required_start: GlobByteOffset(0_u32),
            required_end: GlobByteOffset(4_u32),
        }],
    });
    let compiled = valid.expect("valid glob compiles");
    assert_eq!(compiled.interpreted.len(), 1_usize);

    let bad = service.compile_glob_entry(GlobPoolEntry {
        compiled_patterns: Vec::new(),
        interpreted: vec![InterpretedGlobSnapshot {
            glob_pattern: PatternString("αβ".to_owned()),
            required_start: GlobByteOffset(1_u32),
            required_end: GlobByteOffset(2_u32),
        }],
    });
    assert_eq!(bad.unwrap_err(), PreparedRestoreFault::InvalidGlobBounds);
}

#[test]
fn snapshot_nodes_keeps_an_empty_program_free_of_pool_entries() {
    let kit = instrumentation::recording::Recorder::default();
    let owner = StepSnapshotService::new(kit.clone());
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

//! Unit proofs for [`super::service`] pool deduplication and glob boundary validation.

use super::service::{PoolEncoder, compile_glob_entry, intern_regex, intern_shape};
use crate::prepare::concepts::snapshot::types::{
    GlobByteOffset, GlobPoolEntry, InterpretedGlobSnapshot, PatternString, PreparedRestoreFault,
};
use ryo_table::{CellKind, ColumnName, Shape, ShapeColumn};

#[test]
fn pool_encoder_deduplicates_shapes_and_regexes_and_validates_glob_bounds() {
    let mut pools = PoolEncoder::default();
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("id".to_owned()),
        kind: CellKind::Node,
    }]);
    let s0 = intern_shape(&mut pools, &shape);
    let s1 = intern_shape(&mut pools, &shape);
    assert_eq!(s0, s1);
    assert_eq!(pools.shapes.len(), 1_usize);

    let r0 = intern_regex(&mut pools, PatternString("^abc$".to_owned()));
    let r1 = intern_regex(&mut pools, PatternString("^abc$".to_owned()));
    assert_eq!(r0, r1);
    assert_eq!(pools.regexes.len(), 1_usize);

    let valid = compile_glob_entry(GlobPoolEntry {
        compiled_patterns: vec![PatternString("^.*\\.rs$".to_owned())],
        interpreted: vec![InterpretedGlobSnapshot {
            glob_pattern: PatternString("src/a*.rs".to_owned()),
            required_start: GlobByteOffset(0_u32),
            required_end: GlobByteOffset(4_u32),
        }],
    });
    let compiled = valid.expect("valid glob compiles");
    assert_eq!(compiled.interpreted.len(), 1_usize);

    let bad = compile_glob_entry(GlobPoolEntry {
        compiled_patterns: Vec::new(),
        interpreted: vec![InterpretedGlobSnapshot {
            glob_pattern: PatternString("αβ".to_owned()),
            required_start: GlobByteOffset(1_u32),
            required_end: GlobByteOffset(2_u32),
        }],
    });
    assert_eq!(bad.unwrap_err(), PreparedRestoreFault::InvalidGlobBounds);
}

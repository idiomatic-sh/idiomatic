//! Capacity limits and sentinels for single-IR `DecisionDag` lowering.

use super::types::{AtomSlotIdx, IrNodeIdx};

/// Maximum `DagAtom`s stored per `ShapeIr` (`u64` remaining-atom bitmask).
pub(crate) const MAX_SHAPE_ATOMS: usize = 64;

/// Maximum `ShapeIr` nodes per `NodeClauseIr` (`nodes[0]` = root, `1..64` = field targets).
pub(crate) const MAX_IR_NODES: usize = 64;

/// Sentinel indicating no `ClosedChildScan` atom is discharged by `child_kind_hint`.
pub(crate) const NO_CHILD_KIND_ATOM: AtomSlotIdx = AtomSlotIdx(u8::MAX);

/// Sentinel indicating no active `ShapeIr` node (`Passthrough` or `AscendedParent`).
pub(crate) const NO_IR_NODE: IrNodeIdx = IrNodeIdx(u16::MAX);

/// Maximum operator-spelling allow-set cardinality eligible for `DagAtom::OpExact`.
pub(crate) const MAX_OP_EXACT_WORDS: usize = 8;

/// Maximum exact source-text allow-set cardinality eligible for `DagAtom::SourceExact`.
pub(crate) const MAX_SOURCE_EXACT_WORDS: usize = 64;

/// Maximum exact syntax-fact allow-set cardinality eligible for `DagAtom::FactExact`.
pub(crate) const MAX_FACT_EXACT_WORDS: usize = 64;

/// Maximum source-text allow-set cardinality counted as a selective root filter.
pub(crate) const SELECTIVE_SOURCE_MAX_WORDS: usize = 16;

/// Retained scratch buffer capacity cap during iterative clause lowering.
pub(crate) const LOWER_SCRATCH_RETAIN_CAP: usize = 64;

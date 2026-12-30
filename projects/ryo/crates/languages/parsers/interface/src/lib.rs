//! Standalone, zero-dependency flat preorder parser contract, structural validator,
//! strictly iterative O(1)-stack walker, and reusable invariant harness for Ryo parsers.

pub use crate::contract::connections::check_parser_invariants;
pub use crate::contract::constants::{
    DEEP_NESTING_DEPTH, SHALLOW_NESTING_DEPTH, STACK_PROBE_BYTES,
};
pub use crate::contract::errors::ContractError;
pub use crate::contract::types::{
    ContractVerifier, ParserContractSamples, ProbeNestingDepth, StackByteBudget,
};
pub use crate::draft::types::{
    ArenaDraftNode, DraftAttachState, DraftEmitted, DraftFlattenStep, DraftTreeArena,
};
pub use crate::parser::interface::{ParserServicePort, ParserSessionServicePort};
pub use crate::tree::constants::{
    checked_node_index, checked_offset, node_index_to_usize, offset_to_usize,
};
pub use crate::tree::errors::{ParseError, TreeInvariantError};
pub use crate::tree::schema::{
    DEFAULT_WALK_STACK_CAPACITY, GENTLE_GROWTH_DIVISOR, GENTLE_GROWTH_THRESHOLD, NO_NODE,
    NodeIndex, SourceOffset,
};
pub use crate::tree::types::{
    BufferCapacity, FlatNode, FlatTree, FlatTreeBuilder, LeafClass, NodeCount, OpenNodeHandle,
    ParsedTree, ParserSource, SiblingLink, SiblingPosition, SiblingPresence, SourceSpan,
    ValidatedFlatTree,
};
pub use crate::tree::validation::{validate_flat_tree, validate_monotonic_spans};
pub use crate::walk::errors::FlatWalkError;
pub use crate::walk::interface::FlatVisitorServicePort;
pub use crate::walk::types::{FlatPreorderWalk, WalkControl, WalkInterest};

pub mod contract;
pub mod draft;
pub mod parser;
pub mod tree;
pub mod walk;

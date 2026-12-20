//! Insertion-ordered snapshot pools and their deduplication indices.
use crate::compare::concepts::glob_pattern::types::TextGlobProgram;
use crate::compare::types::SymbolSet;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::types::BoundNode;
use crate::snapshot::schema::{GlobPoolId, RegexPoolId};
use crate::snapshot::types::{
    CallPoolId, GlobPoolEntry, PatternString, ShapePoolId, SymbolSetPoolId, WordList,
};
use regex::bytes::Regex;
use rustc_hash::FxHashMap;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{Count, ShapeColumn};

/// Newtype key wrapping schema columns for pool deduplication.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SnapshotShapeKey(pub(super) Vec<ShapeColumn>);

/// Deduplicating pool builder used while snapshotting a [`crate::prepare::types::PreparedProgram`].
#[derive(Debug, Default)]
pub struct PoolEncoder {
    /// Interned schemas in insertion order.
    pub(crate) shapes: Vec<Shape>,
    /// Lookup from column slice to `ShapePoolId`.
    pub(crate) shape_index: FxHashMap<SnapshotShapeKey, ShapePoolId>,
    /// Interned regex patterns in insertion order.
    pub(crate) regexes: Vec<PatternString>,
    /// Lookup from regex pattern string to `RegexPoolId`.
    pub(crate) regex_index: FxHashMap<PatternString, RegexPoolId>,
    /// Interned glob entries in insertion order.
    pub(crate) globs: Vec<GlobPoolEntry>,
    /// Lookup from `GlobPoolEntry` to `GlobPoolId`.
    pub(crate) glob_index: FxHashMap<GlobPoolEntry, GlobPoolId>,
    /// Interned operator calls in insertion order.
    pub(crate) calls: Vec<OperatorCall>,
    /// Lookup from `OperatorCall` to `CallPoolId`.
    pub(crate) call_index: FxHashMap<OperatorCall, CallPoolId>,
    /// Interned sorted word lists for `SymbolSet`s.
    pub(crate) symbol_sets: Vec<WordList>,
    /// Lookup from word list to `SymbolSetPoolId`.
    pub(crate) symbol_set_index: FxHashMap<WordList, SymbolSetPoolId>,
}

/// Restored shared pools indexed during prepared-program restoration.
#[derive(Debug)]
pub struct RestoredPools {
    /// Restored `Shape` handles.
    pub(crate) shapes: Vec<Shape>,
    /// Compiled `regex::bytes::Regex` handles compiled once per unique pattern.
    pub(crate) regexes: Vec<Regex>,
    /// Compiled `TextGlobProgram` handles compiled once per unique entry.
    pub(crate) globs: Vec<TextGlobProgram>,
    /// Restored `OperatorCall` pool.
    pub(crate) calls: Vec<OperatorCall>,
    /// Rebuilt `SymbolSet` bitmask handles.
    pub(crate) symbol_sets: Vec<SymbolSet>,
    /// Total node count for validating `PlanNodeId` references.
    pub(crate) node_count: Count,
}

/// Restored bound plan nodes in topological execution order.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct RestoredNodes(pub Vec<BoundNode>);

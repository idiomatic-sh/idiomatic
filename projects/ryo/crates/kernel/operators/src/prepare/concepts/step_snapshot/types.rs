//! Insertion-ordered snapshot pools and their deduplication indices.
use crate::compare::concepts::glob_pattern::types::TextGlobProgram;
use crate::compare::types::{Membership, SymbolSet};
use crate::operator_catalog::concepts::arguments::types::FileDomain;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::prefix_snapshot::types::{GlobPoolId, RegexPoolId};
use crate::prepare::concepts::snapshot::types::{
    CallPoolId, GlobPoolEntry, PatternString, ShapePoolId, SymbolSetPoolId, WordList,
};
use crate::prepare::concepts::snapshot::types::{
    FaultRiskSnapshot, FileDomainSnapshot, MembershipSnapshot, MultiplicityBlindnessSnapshot,
    NodeProfileSnapshot, ProbeReachabilitySnapshot, RelationDepsMask, RelationOverflowSnapshot,
    ScanSelectivitySnapshot, SubgraphWeightValue, TraversalCostSnapshot,
};
use crate::prepare::types::{
    FaultRisk, MultiplicityBlindness, NodeProfile, ProbeReachability, RelationDeps, RelationMask,
    RelationOverflow, ScanSelectivity, SubgraphWeight, TraversalCost,
};
use rustc_hash::FxHashMap;
use ryo_table::Count;
use ryo_table::{Shape, ShapeColumn};

/// Newtype key wrapping schema columns for pool deduplication.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SnapshotShapeKey(pub(super) Vec<ShapeColumn>);

/// Deduplicating pool builder used while snapshotting a [`crate::PreparedProgram`].
#[derive(Default)]
pub(crate) struct PoolEncoder {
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

impl From<NodeProfileSnapshot> for NodeProfile {
    fn from(profile: NodeProfileSnapshot) -> Self {
        NodeProfile {
            heavy_traversal: match profile.heavy_traversal {
                TraversalCostSnapshot::Light => TraversalCost::Light,
                TraversalCostSnapshot::Heavy => TraversalCost::Heavy,
            },
            subgraph_weight: SubgraphWeight(profile.subgraph_weight.0),
            unfiltered_scan: match profile.unfiltered_scan {
                ScanSelectivitySnapshot::Selective => ScanSelectivity::Selective,
                ScanSelectivitySnapshot::Unfiltered => ScanSelectivity::Unfiltered,
            },
            subgraph_may_fault: match profile.subgraph_may_fault {
                FaultRiskSnapshot::Clean => FaultRisk::Clean,
                FaultRiskSnapshot::MayFault => FaultRisk::MayFault,
            },
            file_domain: match profile.file_domain {
                FileDomainSnapshot::General => FileDomain::General,
                FileDomainSnapshot::SingleFileClean => FileDomain::SingleFileClean,
            },
            multiplicity_blind: match profile.multiplicity_blind {
                MultiplicityBlindnessSnapshot::Observing => MultiplicityBlindness::Observing,
                MultiplicityBlindnessSnapshot::BlindDirectDedup => {
                    MultiplicityBlindness::BlindDirectDedup
                }
                MultiplicityBlindnessSnapshot::Blind => MultiplicityBlindness::Blind,
            },
            relation_deps: RelationDeps {
                mask: RelationMask(profile.relation_deps_mask.0),
                overflow: match profile.relation_deps_overflow {
                    RelationOverflowSnapshot::Bounded => RelationOverflow::Bounded,
                    RelationOverflowSnapshot::Overflow => RelationOverflow::Overflow,
                },
            },
            probe_reachable: match profile.probe_reachable {
                ProbeReachabilitySnapshot::None => ProbeReachability::None,
                ProbeReachabilitySnapshot::HeavyPartition => ProbeReachability::HeavyPartition,
            },
        }
    }
}

impl From<NodeProfile> for NodeProfileSnapshot {
    fn from(profile: NodeProfile) -> Self {
        NodeProfileSnapshot {
            heavy_traversal: match profile.heavy_traversal {
                TraversalCost::Light => TraversalCostSnapshot::Light,
                TraversalCost::Heavy => TraversalCostSnapshot::Heavy,
            },
            subgraph_weight: SubgraphWeightValue(profile.subgraph_weight.0),
            unfiltered_scan: match profile.unfiltered_scan {
                ScanSelectivity::Selective => ScanSelectivitySnapshot::Selective,
                ScanSelectivity::Unfiltered => ScanSelectivitySnapshot::Unfiltered,
            },
            subgraph_may_fault: match profile.subgraph_may_fault {
                FaultRisk::Clean => FaultRiskSnapshot::Clean,
                FaultRisk::MayFault => FaultRiskSnapshot::MayFault,
            },
            file_domain: match profile.file_domain {
                FileDomain::General => FileDomainSnapshot::General,
                FileDomain::SingleFileClean => FileDomainSnapshot::SingleFileClean,
            },
            multiplicity_blind: match profile.multiplicity_blind {
                MultiplicityBlindness::Observing => MultiplicityBlindnessSnapshot::Observing,
                MultiplicityBlindness::BlindDirectDedup => {
                    MultiplicityBlindnessSnapshot::BlindDirectDedup
                }
                MultiplicityBlindness::Blind => MultiplicityBlindnessSnapshot::Blind,
            },
            relation_deps_mask: RelationDepsMask(profile.relation_deps.mask.0),
            relation_deps_overflow: match profile.relation_deps.overflow {
                RelationOverflow::Bounded => RelationOverflowSnapshot::Bounded,
                RelationOverflow::Overflow => RelationOverflowSnapshot::Overflow,
            },
            probe_reachable: match profile.probe_reachable {
                ProbeReachability::None => ProbeReachabilitySnapshot::None,
                ProbeReachability::HeavyPartition => ProbeReachabilitySnapshot::HeavyPartition,
            },
        }
    }
}

impl From<MembershipSnapshot> for Membership {
    fn from(mode: MembershipSnapshot) -> Self {
        match mode {
            MembershipSnapshot::Inside => Membership::Inside,
            MembershipSnapshot::Outside => Membership::Outside,
            MembershipSnapshot::OutsidePresent => Membership::OutsidePresent,
        }
    }
}

impl From<Membership> for MembershipSnapshot {
    fn from(mode: Membership) -> Self {
        match mode {
            Membership::Inside => MembershipSnapshot::Inside,
            Membership::Outside => MembershipSnapshot::Outside,
            Membership::OutsidePresent => MembershipSnapshot::OutsidePresent,
        }
    }
}
/// Restored shared pools indexed during prepared-program restoration.
pub(crate) struct RestoredPools {
    /// Restored `Shape` handles.
    pub(crate) shapes: Vec<Shape>,
    /// Compiled `regex::bytes::Regex` handles compiled once per unique pattern.
    pub(crate) regexes: Vec<regex::bytes::Regex>,
    /// Compiled `TextGlobProgram` handles compiled once per unique entry.
    pub(crate) globs: Vec<TextGlobProgram>,
    /// Restored `OperatorCall` pool.
    pub(crate) calls: Vec<OperatorCall>,
    /// Rebuilt `SymbolSet` bitmask handles.
    pub(crate) symbol_sets: Vec<SymbolSet>,
    /// Total node count for validating `PlanNodeId` references.
    pub(crate) node_count: Count,
}

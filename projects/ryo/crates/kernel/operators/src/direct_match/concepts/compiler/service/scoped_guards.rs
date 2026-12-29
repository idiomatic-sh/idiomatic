//! Compile-time hoisting of closed `exists ancestor` / `not exists ancestor` guards into walk scopes.
//!
//! Any closed ancestor predicate (`has_captures == Lowered`, no outer-slot joins, explicit trigger
//! AST kinds) on a clause root—or on a positive direct child chain whose intermediate kinds are
//! disjoint from the ancestor's kinds—is lifted out of the per-node VM and deduplicated across the
//! pack into `ScopedGuardTable` (up to 64 unique guards). At runtime, `WalkPassReader` evaluates
//! each live guard once upon entering its trigger scope and exposes the active guard bitmask to
//! `DecisionDag` leaf gates in two bitwise instructions.

use super::vm::{EmitProven, VmCompileConfig};
use super::{classify, vm};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{
    ClauseSpatialRef, CompiledEdge, CompiledPolicy, CompiledShape, TokenRootPresence,
};
use crate::direct_match::schema::{
    ClauseScopedGuards, CompiledClause, DescendBits, RequiredAdjacentToken, RowStrategy,
    RuleOrdinal, ScopedAncestorGuard,
};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SemanticSummaryMask};
use ryo_language::{Flag, KindBits};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, LineSpatialFilter, MatchElement, MatchExtent, Navigation, Seal,
};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

/// Maximum number of unique hoisted scoped ancestor guards per compiled pack (`u64` bitmask).
const MAX_SCOPED_GUARDS: usize = 64;
/// Maximum positive direct child depth searched when hoisting closed ancestor guards.
const MAX_HOIST_CHAIN_DEPTH: usize = 4;

/// Pack-wide deduplicated table of hoisted closed ancestor guards (`0..64`).
pub(in super::super) struct ScopedGuardTable {
    /// Compiled scoped ancestor guards indexed by dense bit position (`0..64`).
    guards: Vec<ScopedAncestorGuard>,
    /// Structural deduplication map from canonical `(trigger_kinds, vm)` key to guard bit ordinal.
    dedup: FxHashMap<String, u8>,
}

impl ScopedGuardTable {
    /// Construct an empty pack-wide scoped-guard interner.
    pub(super) fn new() -> Self {
        Self {
            guards: Vec::new(),
            dedup: FxHashMap::default(),
        }
    }

    /// Consume the interner and produce the finalized guard slice plus per-kind trigger bitmasks.
    pub(super) fn finish(self, max_kind: Count) -> (Box<[ScopedAncestorGuard]>, Box<[u64]>) {
        if self.guards.is_empty() {
            return (Box::new([]), Box::new([]));
        }
        let mut kind_masks = vec![0_u64; max_kind.0];
        for (gid, guard) in self.guards.iter().enumerate() {
            let bit = 1_u64 << gid;
            for &kind in &guard.trigger_kinds {
                let kidx = usize::from(u16::from(kind));
                if let Some(slot) = kind_masks.get_mut(kidx) {
                    *slot |= bit;
                }
            }
        }
        (
            self.guards.into_boxed_slice(),
            kind_masks.into_boxed_slice(),
        )
    }

    /// Intern a closed ancestor target shape, returning its guard bit ordinal (`0..64`) if admitted.
    fn intern(
        &mut self,
        target: &mut CompiledShape,
        node_kinds: KindMask,
    ) -> Result<GuardSlot, DirectCompileError> {
        let mut trigger_kinds: Vec<KindBits> = target.kinds.to_vec();
        trigger_kinds.sort_unstable();
        trigger_kinds.dedup();
        if trigger_kinds.is_empty() {
            return Ok(GuardSlot::Full);
        }
        let needs_ancestors = classify::shape_needs_ancestors(target);
        let (parent_mask, has_parent_mask, grandparent_mask, has_grandparent_mask) =
            extract_parent_prefilters(target);
        let (vm_prog, _op_map) = vm::compile_vm(
            target,
            VmCompileConfig {
                proven: EmitProven::NONE,
                track_anc_all: Flag::Lowered,
                owner_dep_slots: 0,
                node_kinds,
                live_slots: BTreeSet::new(),
            },
            Vec::new(),
        )?;
        let dedup_key = format!("{trigger_kinds:?}|{vm_prog:?}");
        if let Some(&gid) = self.dedup.get(&dedup_key) {
            return Ok(GuardSlot::Assigned {
                gid,
                needs_ancestors,
            });
        }
        if self.guards.len() >= MAX_SCOPED_GUARDS {
            return Ok(GuardSlot::Full);
        }
        let Ok(gid) = u8::try_from(self.guards.len()) else {
            return Ok(GuardSlot::Full);
        };
        let clause = build_guard_clause(vm_prog, needs_ancestors);
        self.guards.push(ScopedAncestorGuard {
            trigger_kinds: trigger_kinds.into_boxed_slice(),
            parent_mask,
            has_parent_mask,
            grandparent_mask,
            has_grandparent_mask,
            clause,
        });
        let prev = self.dedup.insert(dedup_key, gid);
        debug_assert!(prev.is_none(), "scoped guard key must not overwrite slot");
        Ok(GuardSlot::Assigned {
            gid,
            needs_ancestors,
        })
    }
}

/// Outcome of attempting to intern one hoisted ancestor guard.
#[derive(Clone, Copy)]
enum GuardSlot {
    /// Guard table reached the 64-guard cap or target had empty trigger kinds.
    Full,
    /// Guard was interned at bit position `gid`.
    Assigned {
        /// Bit ordinal (`0..64`).
        gid: u8,
        /// Raised when evaluating the guard clause requires active ancestor frames.
        needs_ancestors: Flag,
    },
}

/// Result of hoisting closed ancestor guards out of a single clause's `CompiledShape`.
pub(super) struct HoistOutcome {
    /// Positive (`req`) and negative (`forbid`) scoped-guard bitmasks for the clause.
    pub(super) guards: ClauseScopedGuards,
    /// Raised when any hoisted guard requires `WalkPassReader` to maintain `ancestors`.
    pub(super) needs_ancestors: Flag,
    /// Detached positive guard targets whose required syntax kinds must still feed tree screening.
    pub(super) hoisted_positive_targets: Vec<CompiledShape>,
}

/// Build the minimal zero-capture probe `CompiledClause` backing one `ScopedAncestorGuard`.
fn build_guard_clause(
    vm: crate::direct_match::concepts::vm_ir::ops::VmProgram,
    needs_ancestors: Flag,
) -> CompiledClause {
    CompiledClause {
        rule: RuleOrdinal(0),
        clause_in_rule: Count(0),
        vm,
        root_needles: Box::new([]),
        token_root: TokenRootPresence::NodeOnly,
        line_spatial: LineSpatialFilter::Any,
        spatial_ref: ClauseSpatialRef::None,
        anc_count_queries: Box::new([]),
        extent: MatchExtent::Single,
        file_guards: Box::new([]),
        file_or_groups: Box::new([]),
        conditions: Box::new([]),
        or_groups: Box::new([]),
        policy: CompiledPolicy::Unconditional,
        literal_groups: Box::new([]),
        regex_ids: Box::new([]),
        needs_tokens: Flag::Lowered,
        needs_cfg: Flag::Lowered,
        rows: RowStrategy::Scalar,
        uses_index: Flag::Lowered,
        indexed_slots: Box::new([]),
        first_byte: [u64::MAX; 2],
        root_needs_tokens: Flag::Lowered,
        reuses_root_tokens: Flag::Lowered,
        needs_ancestors,
        exclude_in_root: Flag::Lowered,
        required_semantic: SemanticSummaryMask::EMPTY,
        req_node_mask: KindMask::EMPTY,
        req_node_mask_any: Flag::Lowered,
        req_token_mask: KindMask::EMPTY,
        req_token_mask_any: Flag::Lowered,
        required_node_kinds: Box::new([]),
        required_token_kinds: Box::new([]),
        required_adj_token_kind: RequiredAdjacentToken::Any,
        descend_bits: DescendBits::empty(),
        descend_unknown: Flag::Lowered,
        scoped_guards: ClauseScopedGuards::EMPTY,
    }
}

/// Extract optional immediate-parent and grandparent `KindMask` prefilters from direct `Parent` edges.
fn extract_parent_prefilters(shape: &CompiledShape) -> (KindMask, Flag, KindMask, Flag) {
    let mut parent_mask = KindMask::EMPTY;
    let mut has_parent = Flag::Lowered;
    let mut grandparent_mask = KindMask::EMPTY;
    let mut has_grandparent = Flag::Lowered;
    for edge in &shape.edges {
        if edge.navigation == Navigation::Parent
            && edge.seal == Seal::Exists
            && matches!(edge.through, EdgePath::Direct)
            && !edge.target.kinds.is_empty()
        {
            parent_mask = edge.target.kinds.iter().copied().collect();
            has_parent = Flag::Raised;
            for grand in &edge.target.edges {
                if grand.navigation == Navigation::Parent
                    && grand.seal == Seal::Exists
                    && matches!(grand.through, EdgePath::Direct)
                    && !grand.target.kinds.is_empty()
                {
                    grandparent_mask = grand.target.kinds.iter().copied().collect();
                    has_grandparent = Flag::Raised;
                    break;
                }
            }
            break;
        }
    }
    (parent_mask, has_parent, grandparent_mask, has_grandparent)
}

/// Iteratively verify that `shape` is a closed node-only predicate free of captures and outer joins.
fn shape_is_closed_guard(shape: &CompiledShape) -> Flag {
    if shape.element != MatchElement::Node
        || shape.kinds.is_empty()
        || shape.has_captures == Flag::Raised
        || shape.uses_index == Flag::Raised
    {
        return Flag::Lowered;
    }
    let mut stack: Vec<&CompiledShape> = vec![shape];
    while let Some(cur) = stack.pop() {
        if cur.element != MatchElement::Node
            || cur.capture != CaptureMode::Local
            || cur.has_captures == Flag::Raised
            || cur.uses_index == Flag::Raised
            || !cur.join_tests.is_empty()
            || !cur.field_index_tests.is_empty()
        {
            return Flag::Lowered;
        }
        for edge in &cur.edges {
            if !matches!(edge.key, EdgeKey::Unkeyed) {
                return Flag::Lowered;
            }
            stack.push(&edge.target);
        }
    }
    Flag::Raised
}

/// Test whether `edge` is a closed direct `exists ancestor` / `not exists ancestor` guard eligible for hoisting.
fn edge_is_hoistable_ancestor(edge: &CompiledEdge, ancestor_chain_kinds: &[&[KindBits]]) -> Flag {
    if edge.navigation != Navigation::Ancestor
        || !matches!(edge.seal, Seal::Exists | Seal::Absent)
        || !matches!(edge.through, EdgePath::Direct)
        || !matches!(edge.key, EdgeKey::Unkeyed)
        || shape_is_closed_guard(&edge.target) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    for &chain_kinds in ancestor_chain_kinds {
        if chain_kinds.is_empty() {
            return Flag::Lowered;
        }
        for &target_kind in &edge.target.kinds {
            if chain_kinds.contains(&target_kind) {
                return Flag::Lowered;
            }
        }
    }
    Flag::Raised
}

/// Recursively hoist eligible closed `Ancestor` edges from `shape` and positive direct child chains.
fn hoist_from_shape(
    shape: &mut CompiledShape,
    chain_kinds: &mut Vec<Box<[KindBits]>>,
    table: &mut ScopedGuardTable,
    node_kinds: KindMask,
    out: &mut HoistOutcome,
) -> Result<(), DirectCompileError> {
    let mut kept: Vec<CompiledEdge> = Vec::with_capacity(shape.edges.len());
    let old_edges = std::mem::replace(&mut shape.edges, Box::new([]));
    let chain_refs: Vec<&[KindBits]> = chain_kinds.iter().map(Box::as_ref).collect();
    for mut edge in old_edges.into_vec() {
        if edge_is_hoistable_ancestor(&edge, &chain_refs) == Flag::Raised {
            let seal = edge.seal;
            let mut target = edge.target;
            match table.intern(&mut target, node_kinds)? {
                GuardSlot::Assigned {
                    gid,
                    needs_ancestors,
                } => {
                    let bit = 1_u64 << gid;
                    if seal == Seal::Exists {
                        out.guards.req |= bit;
                        out.hoisted_positive_targets.push(target);
                    } else {
                        out.guards.forbid |= bit;
                    }
                    if needs_ancestors == Flag::Raised {
                        out.needs_ancestors = Flag::Raised;
                    }
                }
                GuardSlot::Full => {
                    edge.target = target;
                    kept.push(edge);
                }
            }
        } else {
            kept.push(edge);
        }
    }
    if chain_kinds.len() < MAX_HOIST_CHAIN_DEPTH && !shape.kinds.is_empty() {
        chain_kinds.push(shape.kinds.clone());
        for edge in &mut kept {
            let positive_direct_child =
                matches!(edge.navigation, Navigation::Field(_) | Navigation::Child)
                    && matches!(edge.seal, Seal::Exists | Seal::First | Seal::Last)
                    && matches!(edge.through, EdgePath::Direct);
            if positive_direct_child {
                hoist_from_shape(&mut edge.target, chain_kinds, table, node_kinds, out)?;
            }
        }
        let popped = chain_kinds.pop();
        debug_assert!(
            popped.is_some(),
            "hoist chain_kinds stack must stay balanced"
        );
    }
    shape.edges = kept.into_boxed_slice();
    Ok(())
}

/// Hoist all eligible closed `exists ancestor` / `not exists ancestor` guards out of `root`.
pub(super) fn hoist_closed_ancestor_guards(
    root: &mut CompiledShape,
    table: &mut ScopedGuardTable,
    node_kinds: KindMask,
) -> Result<HoistOutcome, DirectCompileError> {
    let mut out = HoistOutcome {
        guards: ClauseScopedGuards::EMPTY,
        needs_ancestors: Flag::Lowered,
        hoisted_positive_targets: Vec::new(),
    };
    if root.element != MatchElement::Node {
        return Ok(out);
    }
    let mut chain_kinds: Vec<Box<[KindBits]>> = Vec::with_capacity(MAX_HOIST_CHAIN_DEPTH);
    hoist_from_shape(root, &mut chain_kinds, table, node_kinds, &mut out)?;
    Ok(out)
}

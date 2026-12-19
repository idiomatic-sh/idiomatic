//! Internal compiler state, deduplication keys, and intermediate prefix pattern graphs.

use super::constants::MAX_PATTERN_REGS;
use super::types::FieldConstraint;
use super::types::PrefixPhysicalCol;
use super::types::{
    AxisPatternDir, BytePredicate, CheckPolarity, ChildCountSpec, ExistentialCheck, FieldCondition,
    Lowering, NodeCheck, PatternGuard, PrefixAtom, PrefixCondition, PrefixDedup, PrefixMatcher,
    PrefixMatcherId, PrefixMaterializeMode, PrefixNodeBinding, PrefixOutCol, PrefixPatternBytes,
    PrefixPredicateId, PrefixReg, PrefixTextId, SyntaxPrefixProgram, TreePattern, UnionBranch,
};
use crate::compare::types::LiteralWord;
use crate::compare::types::Scalar;
use crate::operands::types::ExistsMark;
use crate::prepare::types::BoundNode;
use crate::steps::types::RelationInput;
use crate::steps::types::SourceOrdinal;
use rustc_hash::FxHashMap;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_tree::tree_read::types::Presence;

/// Zero-allocation column lookup over either a single-source or two-source `Select` input map.
#[derive(Clone, Copy, Debug)]
pub enum PrefixColMap<'a> {
    /// Single-source column table (`source == 0`).
    Single(&'a [PrefixOutCol]),
    /// Two-source column tables (`source == 0` -> `left`, `source == 1` -> `right`), mapped to merged regs.
    Pair {
        /// Left source columns mapped to dense register indices.
        left: &'a [PrefixOutCol],
        /// Right source columns mapped to dense register indices.
        right: &'a [PrefixOutCol],
    },
    /// Single side of a two-source operator (`source == expected_source`).
    Side {
        /// Expected source ordinal (`0` or `1`).
        source: SourceOrdinal,
        /// Column table for that side.
        cols: &'a [PrefixOutCol],
    },
}

/// Deduplication key for [`BytePredicate`]s compiled into `SyntaxPrefixProgram::predicates`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PredKey {
    /// Exact byte equality.
    Eq(PrefixPatternBytes),
    /// Exact byte inequality.
    Ne(PrefixPatternBytes),
    /// Sorted unique byte-slice membership.
    InSet(Box<[PrefixPatternBytes]>),
    /// Negated sorted unique byte-slice membership.
    NotInSet(Box<[PrefixPatternBytes]>),
    /// Prefix match.
    StartsWith(PrefixPatternBytes),
    /// Suffix match.
    EndsWith(PrefixPatternBytes),
    /// Byte regex pattern string.
    Regex(Box<str>),
    /// Compiled and interpreted glob pattern strings.
    Glob(Box<[Box<str>]>, Box<[Box<str>]>),
}

/// Deduplication key for [`PrefixMatcher`]s compiled into `SyntaxPrefixProgram::matchers`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum MatcherKey {
    /// Single-node Wave C3b CSR matcher.
    SingleNode {
        /// Underlying `Elements` relation input.
        relation: RelationInput,
        /// Sorted unique kind words enabling CSR dispatch.
        required_kinds: Box<[LiteralWord]>,
        /// Normalized element filter condition.
        condition: PrefixCondition,
        /// Whether base tree projection reads column 2 (`text`).
        reads_base_text: Presence,
    },
    /// Multi-hop Wave C3c tree-pattern matcher.
    TreePattern {
        /// Underlying `Elements` relation input.
        relation: RelationInput,
        /// Optional underlying `Edges` relation input.
        edges_relation: Option<RelationInput>,
        /// Canonical compiled tree pattern.
        pattern: Box<TreePattern>,
    },
    /// Wave C3d union of compatible `SingleNode`/`TreePattern` branches.
    Union {
        /// Deduplicated branch matchers paired with aligned output column recipes.
        branches: Box<[UnionBranch]>,
    },
}

/// Compile-time state of one tree-position register inside a [`ChainState`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegState {
    /// Accumulated kind/text/span-regex filter on this register.
    pub(crate) expr: CompiledExpr,
    /// Accumulated `tree.field_of(pos)` constraint on this register.
    pub(crate) field: FieldCondition,
    /// Whether this register came from an `Edges.child` requiring `pos != 0 && parent_of(pos) != pos`.
    pub(crate) must_have_parent: Presence,
    /// Whether the underlying `Elements` projection for this register read column 2 (`text`).
    pub(crate) reads_base_text: Presence,
    /// Whether this register came from an unfiltered `Elements` source reading text (fault-sensitive).
    pub(crate) unfiltered_text_source: Presence,
}

/// Structural link connecting two registers inside a compile-time [`ChainState`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ChainLink {
    /// Direct tree edge (`parent_of(child) == parent`, `child != 0`, `parent != child`).
    ParentChild {
        /// Parent register.
        parent: PrefixReg,
        /// Child register.
        child: PrefixReg,
    },
    /// Native axis traversal from `from` to `related` constrained by `domain`.
    Axis {
        /// Origin register.
        from: PrefixReg,
        /// Reached relative register.
        related: PrefixReg,
        /// Axis traversal direction.
        direction: AxisPatternDir,
        /// Domain admission check.
        domain: NodeCheck,
        /// Existence-only stopping policy.
        exists: ExistsMark,
    },
}

/// Compile-time provenance accumulated along single-node and multi-hop syntax prefix DAGs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainState {
    /// Underlying `TreeForm::Elements` relation input, if any register came from `Elements`.
    pub(crate) elements_rel: Option<RelationInput>,
    /// Underlying `TreeForm::Edges` relation input, if any edge/axis came from `Edges`.
    pub(crate) edges_rel: Option<RelationInput>,
    /// Per-register compile-time state (`1..=MAX_PATTERN_REGS`).
    pub(crate) regs: Vec<RegState>,
    /// Structural parent/child and axis links connecting `regs`.
    pub(crate) links: Vec<ChainLink>,
    /// Pairwise and ordinal guards on `regs`.
    pub(crate) guards: Vec<PatternGuard>,
    /// Semi-join / anti-join witness probes attached to `regs`.
    pub(crate) checks: Vec<ExistentialCheck>,
    /// Direct child-count specifications referenced by `guards` and `output_cols`.
    pub(crate) child_counts: Vec<ChildCountSpec>,
    /// Sorted unique kind words from upstream text-reading `Select` nodes requiring span validation.
    pub(crate) upstream_text_kinds: Vec<LiteralWord>,
    /// Sorted unique non-empty field words from upstream field-bucketed text-reading nodes.
    pub(crate) upstream_text_fields: Vec<LiteralWord>,
    /// Sorted unique kind words from `NotExists` / axis-domain text-reading nodes (validated on non-empty left).
    pub(crate) rhs_text_kinds: Vec<LiteralWord>,
    /// Sorted unique non-empty field words from `NotExists` / axis-domain text-reading nodes.
    pub(crate) rhs_text_fields: Vec<LiteralWord>,
    /// Whether an unfiltered upstream text-reading source requires a once-per-file full span check.
    pub(crate) upstream_all_spans: Presence,
    /// Whether an unfiltered RHS/probed text-reading source requires a once-per-file full span check on non-empty left.
    pub(crate) rhs_all_spans: Presence,
    /// Output columns in physical table order.
    pub(crate) output_cols: Box<[PrefixOutCol]>,
    /// Whether an earlier step already deduplicated rows without preserving unique keys.
    pub(crate) dedup: PrefixDedup,
    /// Whether this node materializes directly or delegates non-empty results to `RunService`.
    pub(crate) mode: PrefixMaterializeMode,
}

/// Intermediate boolean expression produced while compiling `Select` / `SourceMatches` chains.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompiledExpr {
    /// Constant true (no additional filter).
    True,
    /// Constant false (unsatisfiable filter).
    False,
    /// Single atomic predicate.
    Atom(PrefixAtom),
    /// Negated sub-expression.
    Not(Box<CompiledExpr>),
    /// Conjunction of sub-expressions.
    And(Vec<CompiledExpr>),
    /// Disjunction of sub-expressions.
    Or(Vec<CompiledExpr>),
}

/// Lattice of required dictionary kind words extracted from a [`CompiledExpr`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum KindConstraint {
    /// No finite positive kind constraint yet.
    Any,
    /// Sorted unique set of allowed kind words (may be empty if contradictory).
    Only(Vec<LiteralWord>),
}

/// Temporary compiler builder holding deduplicated predicates, constant texts, and matchers during `prepare`.
#[derive(Default, Debug)]
pub struct PrefixCompiler {
    /// Deduplicated byte predicates.
    pub(crate) predicates: Vec<BytePredicate>,
    /// Predicate key -> dense [`PrefixPredicateId`].
    pub(crate) pred_index: FxHashMap<PredKey, PrefixPredicateId>,
    /// Deduplicated constant UTF-8 text literals for lazy interning (`Extend`).
    pub(crate) texts: Vec<PrefixPatternBytes>,
    /// Constant UTF-8 text bytes -> dense [`PrefixTextId`].
    pub(crate) text_index: FxHashMap<PrefixPatternBytes, PrefixTextId>,
    /// Deduplicated single-node, multi-hop, and union matchers.
    pub(crate) matchers: Vec<PrefixMatcher>,
    /// Matcher key -> dense [`PrefixMatcherId`].
    pub(crate) matcher_index: FxHashMap<MatcherKey, PrefixMatcherId>,
}

/// Result of compiling one `BoundNode` during prefix program construction.
#[derive(Debug, PartialEq, Eq)]
pub enum StepResult {
    /// Single tree-pattern or single-node chain.
    Single(Box<ChainState>),
    /// Fused multi-branch union of compatible `Direct` chains.
    Union(Vec<ChainState>),
}

/// Compiled [`TreePattern`] paired with output columns remapped to emitted hit slots `0..emit_regs.len()`.
#[derive(Debug, PartialEq, Eq)]
pub struct BuiltPattern {
    /// Canonical multi-hop tree pattern ready for deduplication.
    pub pattern: TreePattern,
    /// Output columns whose `Tree(slot, col)` indices directly address `emit_regs`.
    pub remapped_output: Box<[PrefixOutCol]>,
}

/// Single-chain results indexed by producer node for the current plan.
#[derive(Clone, Copy, Debug, Default)]
pub struct Chains<'a>(pub(crate) &'a [Option<ChainState>]);

/// Fused branches indexed by producer node for the current plan.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unions<'a>(pub(crate) &'a [Option<Vec<ChainState>>]);

/// Corresponding per-node outputs from matcher registration.
#[derive(Debug, Default)]
pub struct NodeBindings {
    /// Projection recipe for each node that can materialize prefix hits.
    pub(crate) node_to_binding: Vec<Option<PrefixNodeBinding>>,
    /// Matching traversal for each optimized node.
    pub(crate) node_to_matcher: Vec<Option<PrefixMatcherId>>,
}

/// Physical outputs in projection order, borrowed before matcher emission.
impl AsRef<[PrefixOutCol]> for ChainState {
    fn as_ref(&self) -> &[PrefixOutCol] {
        &self.output_cols
    }
}

/// Witnesses retained by the lowered chain in evaluation order.
impl AsRef<[ExistentialCheck]> for ChainState {
    fn as_ref(&self) -> &[ExistentialCheck] {
        &self.checks
    }
}

impl<T> From<Lowering<T>> for Option<T> {
    fn from(decision: Lowering<T>) -> Self {
        match decision {
            Lowering::Compiled(value) => Some(value),
            Lowering::Declined => None,
        }
    }
}

/// Inspect which register a witness constrains and whether it must exist.
impl From<&ExistentialCheck> for (PrefixReg, CheckPolarity) {
    fn from(check: &ExistentialCheck) -> Self {
        (check.host, check.polarity)
    }
}

/// Physical projection of one supported tree relation, before filters or joins.
pub(crate) enum TreeProjection<'a> {
    /// A single node register.
    Elements(RelationInput, &'a [ColumnNumber], &'a Shape),
    /// A parent register followed by its child.
    Edges(RelationInput, &'a [ColumnNumber], &'a Shape),
}

impl From<TreeProjection<'_>> for Option<ChainState> {
    fn from(projection: TreeProjection<'_>) -> Self {
        let (elements_rel, edges_rel, columns, shape) = match projection {
            TreeProjection::Elements(rel, cols, shape) => (Some(rel), None, cols, shape),
            TreeProjection::Edges(rel, cols, shape) => (None, Some(rel), cols, shape),
        };
        let width = shape.as_ref().len();
        if !columns.is_empty() && columns.len() != width {
            return None;
        }
        let mut output_cols = Vec::with_capacity(width);
        let mut reads_base_text = Presence::Absent;
        for index in 0..width {
            let ordinal = if let Some(column) = columns.get(index) {
                u32::from(*column)
            } else {
                let Ok(raw) = u32::try_from(index) else {
                    return None;
                };
                raw
            };
            let (reg, col) = match (edges_rel, ordinal) {
                (_, 0) => (PrefixReg(0), PrefixPhysicalCol::Id),
                (None, 1) => (PrefixReg(0), PrefixPhysicalCol::Kind),
                (None, 2) => {
                    reads_base_text = Presence::Present;
                    (PrefixReg(0), PrefixPhysicalCol::Text)
                }
                (None, 3) => (PrefixReg(0), PrefixPhysicalCol::File),
                (None, 4) => (PrefixReg(0), PrefixPhysicalCol::Span),
                (Some(_), 1) => (PrefixReg(1), PrefixPhysicalCol::Id),
                (Some(_), 2) => (PrefixReg(1), PrefixPhysicalCol::Ordinal),
                (Some(_), 3) => (PrefixReg(1), PrefixPhysicalCol::Field),
                (Some(_), 4) => (PrefixReg(1), PrefixPhysicalCol::File),
                _ => return None,
            };
            output_cols.push(PrefixOutCol::Tree(reg, col));
        }
        let register = |must_have_parent| RegState {
            expr: CompiledExpr::True,
            field: FieldCondition::default(),
            must_have_parent,
            reads_base_text,
            unfiltered_text_source: reads_base_text,
        };
        let (regs, links) = if edges_rel.is_some() {
            (
                vec![register(Presence::Absent), register(Presence::Present)],
                vec![ChainLink::ParentChild {
                    parent: PrefixReg(0),
                    child: PrefixReg(1),
                }],
            )
        } else {
            (vec![register(Presence::Absent)], Vec::new())
        };
        Some(ChainState {
            elements_rel,
            edges_rel,
            regs,
            links,
            guards: Vec::new(),
            checks: Vec::new(),
            child_counts: Vec::new(),
            upstream_text_kinds: Vec::new(),
            upstream_text_fields: Vec::new(),
            rhs_text_kinds: Vec::new(),
            rhs_text_fields: Vec::new(),
            upstream_all_spans: Presence::Absent,
            rhs_all_spans: Presence::Absent,
            output_cols: output_cols.into_boxed_slice(),
            dedup: PrefixDedup::None,
            mode: PrefixMaterializeMode::Direct,
        })
    }
}
/// Scalar reference in the coordinate system of one projection.
pub(crate) struct PrefixColumnProjection<'a>(pub &'a Scalar, pub PrefixColMap<'a>);
impl From<PrefixColumnProjection<'_>> for Option<PrefixOutCol> {
    fn from(PrefixColumnProjection(scalar, cols): PrefixColumnProjection<'_>) -> Self {
        let Scalar::Column(source, column, _) = scalar else {
            return None;
        };
        let slice = match cols {
            PrefixColMap::Single(slice) if usize::from(*source) == 0 => slice,
            PrefixColMap::Pair { left, right } => match usize::from(*source) {
                0 => left,
                1 => right,
                _ => return None,
            },
            PrefixColMap::Side {
                source: expected,
                cols: slice,
            } if *source == expected => slice,
            PrefixColMap::Single(_) | PrefixColMap::Side { .. } => return None,
        };
        let Ok(index) = usize::try_from(u32::from(*column)) else {
            return None;
        };
        slice.get(index).copied()
    }
}

/// Expression paired with kind facts already established by dispatch.
pub(crate) struct ResidualFilter<'a>(pub CompiledExpr, pub &'a [LiteralWord]);
/// A projected distinct result can skip deduplication only when the prior plan
/// retained unique rows and the new output still determines every register.
impl From<(&ChainState, PrefixDedup)> for PrefixDedup {
    fn from((chain, prior): (&ChainState, PrefixDedup)) -> Self {
        if prior == Self::Distinct {
            return Self::Distinct;
        }
        let reg_count = chain.regs.len();
        let mut known = [false; MAX_PATTERN_REGS];
        for col in &chain.output_cols {
            if let PrefixOutCol::Tree(reg, PrefixPhysicalCol::Id) = col
                && let Some(slot) = known.get_mut(usize::from(reg.0))
            {
                *slot = true;
            }
        }
        let mut changed = true;
        while changed {
            changed = false;
            for link in &chain.links {
                match link {
                    ChainLink::ParentChild { parent, child } => {
                        if known.get(usize::from(child.0)).copied() == Some(true)
                            && known.get(usize::from(parent.0)).copied() == Some(false)
                            && let Some(slot) = known.get_mut(usize::from(parent.0))
                        {
                            *slot = true;
                            changed = true;
                        }
                    }
                    ChainLink::Axis {
                        from,
                        related,
                        direction:
                            AxisPatternDir::Parent
                            | AxisPatternDir::NearestAncestor
                            | AxisPatternDir::NextSibling
                            | AxisPatternDir::PreviousSibling,
                        ..
                    } => {
                        if known.get(usize::from(from.0)).copied() == Some(true)
                            && known.get(usize::from(related.0)).copied() == Some(false)
                            && let Some(slot) = known.get_mut(usize::from(related.0))
                        {
                            *slot = true;
                            changed = true;
                        }
                    }
                    ChainLink::Axis { .. } => {}
                }
            }
        }
        if known.iter().take(reg_count).all(|&is_known| is_known) {
            Self::None
        } else {
            Self::Distinct
        }
    }
}

/// Check that all registers in `chain` form a single connected component over `chain.links`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Connectivity {
    /// Each register can be reached from register zero.
    Connected,
    /// At least one register cannot be reached.
    Disconnected,
}
impl From<&ChainState> for Connectivity {
    fn from(chain: &ChainState) -> Self {
        let reg_count = chain.regs.len();
        if reg_count <= 1 {
            return Self::Connected;
        }
        let mut visited = 1_u16;
        loop {
            let before = visited;
            for link in &chain.links {
                let (lhs, rhs) = match link {
                    ChainLink::ParentChild { parent, child } => (parent.0, child.0),
                    ChainLink::Axis { from, related, .. } => (from.0, related.0),
                };
                let bits = (1_u16 << lhs) | (1_u16 << rhs);
                if (visited & bits) != 0 {
                    visited |= bits;
                }
            }
            if visited == before {
                break;
            }
        }
        let all_mask = (1_u16 << reg_count) - 1;
        if (visited & all_mask) == all_mask {
            Self::Connected
        } else {
            Self::Disconnected
        }
    }
}

/// A single elements source with no structural constraints or validation buckets.
pub(crate) struct SingleNode<'a> {
    /// The base relation.
    pub relation: RelationInput,
    /// The only register, whose filter can be evaluated directly.
    pub reg: &'a RegState,
}
impl<'a> TryFrom<&'a ChainState> for SingleNode<'a> {
    type Error = ();
    fn try_from(chain: &'a ChainState) -> Result<Self, Self::Error> {
        let [reg] = chain.regs.as_slice() else {
            return Err(());
        };
        let pure = chain.edges_rel.is_none()
            && chain.links.is_empty()
            && chain.guards.is_empty()
            && chain.checks.is_empty()
            && chain.child_counts.is_empty()
            && chain.upstream_text_kinds.is_empty()
            && chain.upstream_text_fields.is_empty()
            && chain.rhs_text_kinds.is_empty()
            && chain.rhs_text_fields.is_empty()
            && chain.upstream_all_spans == Presence::Absent
            && chain.rhs_all_spans == Presence::Absent
            && (FieldConstraint::from(&reg.field) == FieldConstraint::Always
                && reg.must_have_parent == Presence::Absent)
            && chain.output_cols.iter().all(|col| {
                !matches!(
                    col,
                    PrefixOutCol::Tree(_, PrefixPhysicalCol::Ordinal | PrefixPhysicalCol::Field)
                        | PrefixOutCol::ChildCount(..)
                )
            });
        if !pure {
            return Err(());
        }
        Ok(Self {
            relation: chain.elements_rel.ok_or(())?,
            reg,
        })
    }
}

/// Crate-internal wrapper for a restored [`SyntaxPrefixProgram`].
pub(crate) struct RestoredSyntaxPrefix(pub(crate) SyntaxPrefixProgram);

/// Validated snapshot payload before rebuilding derived indexes and the fingerprint.
pub(crate) struct RestoredPrefix<'a> {
    /// Nodes from the restored program graph.
    pub nodes: &'a [BoundNode],
    /// Grammar kind words in code order.
    pub kind_words: Box<[LiteralWord]>,
    /// Predicates in the original interning order.
    pub predicates: Box<[BytePredicate]>,
    /// Constant text pool.
    pub texts: Box<[PrefixPatternBytes]>,
    /// Validated matcher plans.
    pub matchers: Box<[PrefixMatcher]>,
    /// Checked node mappings.
    pub bindings: NodeBindings,
}

/// Sink accumulating kind/field/full-span validation requirements from an upstream or RHS chain.
pub(crate) struct TextBucketSink<'a> {
    /// Kind words whose `TextCarriage::Carries` spans require validation.
    pub kinds: &'a mut Vec<LiteralWord>,
    /// Positive non-empty field words whose `TextCarriage::Carries` spans require validation.
    pub fields: &'a mut Vec<LiteralWord>,
    /// Raised to `Present` when any text-reading source lacked a finite kind/field bucket.
    pub all_spans: &'a mut Presence,
}

/// Promote all right-hand-side (`Axis` / `Antijoin` / `Probed`) text-validation buckets to upstream
/// so a subsequent filter cannot short-circuit to `Empty` before validating a non-empty RHS pull.
pub(crate) struct FilterInput<'a>(pub &'a ChainState);
/// Crate-internal wrapper for a promoted [`ChainState`] built from [`FilterInput`].
pub(crate) struct FilterChainState(pub(crate) ChainState);
impl From<FilterInput<'_>> for FilterChainState {
    fn from(FilterInput(source): FilterInput<'_>) -> Self {
        let mut chain = source.clone();
        if !chain.rhs_text_kinds.is_empty() {
            chain.upstream_text_kinds.append(&mut chain.rhs_text_kinds);
        }
        if !chain.rhs_text_fields.is_empty() {
            chain
                .upstream_text_fields
                .append(&mut chain.rhs_text_fields);
        }
        if chain.rhs_all_spans == Presence::Present {
            chain.upstream_all_spans = Presence::Present;
            chain.rhs_all_spans = Presence::Absent;
        }
        Self(chain)
    }
}
/// Collect all upstream text-reading kind, field, and full-span validation requirements from `chain`.
impl<'a> Extend<&'a ChainState> for TextBucketSink<'_> {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = &'a ChainState>,
    {
        for chain in iter {
            self.kinds.extend_from_slice(&chain.upstream_text_kinds);
            self.kinds.extend_from_slice(&chain.rhs_text_kinds);
            self.fields.extend_from_slice(&chain.upstream_text_fields);
            self.fields.extend_from_slice(&chain.rhs_text_fields);
            if chain.upstream_all_spans == Presence::Present
                || chain.rhs_all_spans == Presence::Present
            {
                *self.all_spans = Presence::Present;
            }
            for reg in &chain.regs {
                if reg.reads_base_text != Presence::Present {
                    continue;
                }
                if reg.unfiltered_text_source == Presence::Present {
                    *self.all_spans = Presence::Present;
                } else if let KindConstraint::Only(words) =
                    KindConstraint::from((&reg.expr, Presence::Present))
                    && !words.is_empty()
                {
                    self.kinds.extend(words);
                } else {
                    *self.all_spans = Presence::Present;
                }
            }
        }
    }
}

/// Effect of lowering one scalar onto the selected field register.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldBinding {
    /// Another scalar category may handle this expression.
    NotField,
    /// Register constraints were refined successfully.
    Applied,
    /// Missing register or contradictory field restrictions.
    Impossible,
}

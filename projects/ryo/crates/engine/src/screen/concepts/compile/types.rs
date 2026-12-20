//! Witness algebra types, compiled witness program, and per-binding root plans.
use crate::screen::concepts::cost::types::WitnessFamily;
use crate::screen::concepts::exact::types::ExactColumn;
use crate::screen::concepts::exact::types::LocationColumn;
use crate::screen::concepts::exact::types::RowDerivation;
use crate::screen::concepts::word_patterns::types::{CompiledPattern, PatternKey, PatternText};
use rustc_hash::FxHashMap;
use ryo_language::connection::concepts::vocabulary::types::DeclaredColumn;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::WholeNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::{Expansions, Relation};
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::{FieldCode, KindBits, Presence};
use std::sync::Arc;

/// Scope identifier tagging a worker cache slot for one `WitnessProgram`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ScopeTag(pub u64);

/// Index of a node-domain instruction inside [`WitnessProgram`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DomainId(pub usize);

/// Index of a file-need instruction inside [`WitnessProgram`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NeedId(pub usize);

/// Index of a fact relation slot inside [`WitnessProgram`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FactSlot(pub usize);

/// Index of a compiled pattern slot inside [`WitnessProgram`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PatternSlot(pub usize);

/// Index of a prepared witness root inside [`WitnessProgram`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RootIndex(pub usize);

/// Polarity of a predicate test.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Polarity {
    /// Predicate must hold.
    Positive,
}

/// Logical combinator for a grouped multi-term file need.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ConjunctionKind {
    /// Every term must hold.
    All,
    /// At least one term must hold.
    Any,
}

/// Tree edge traversal direction for a compiled lazy witness path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum StepDirection {
    /// Walk upward toward parent.
    ToParent,
    /// Walk downward toward children.
    ToChild,
}

/// Whether a compiled lazy witness path tests direct neighbors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ReachMode {
    /// Direct parent or direct child edge only.
    Direct,
}

/// Whether a witness fact relation is filled by the target language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FactAvailability {
    /// Filled by the language.
    Available,
    /// Not filled by the language.
    Unavailable,
}

/// Whether a witness fact can participate in exact node certificates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ExactEligibility {
    /// Relation rows map uniquely to tree positions and may back exact proofs.
    Eligible,
    /// Relation cannot back an exact certificate.
    Ineligible,
}

/// Whether a domain instruction depends only on syntax-tree properties.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum SyntaxOnlyFlag {
    /// Depends only on the file's syntax tree and words.
    #[default]
    SyntaxOnly,
    /// Depends on one or more filled fact relations.
    ReadsFacts,
}

/// Boolean target value for a `CellKind::Flag` fact column test.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FlagTarget {
    /// Matches raw flag cell `0` (`false`).
    False,
    /// Matches raw flag cell `1` (`true`).
    True,
}

/// Scalar value test evaluated directly on raw `CellKind::Number` or `CellKind::Flag` fact cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FactScalarTest {
    /// Signed 64-bit integer comparison (`cell.cast_signed() <comparator> value`), excluding `u64::MAX` NULLs.
    Number {
        /// Comparison operator (`=`, `!=`, `<`, `<=`, `>`, `>=`).
        comparator: Comparator,
        /// Right-hand signed integer constant.
        value: WholeNumber,
    },
    /// Exact boolean flag comparison (`1` for `True`, `0` for `False`), excluding `u64::MAX` NULLs.
    Flag(FlagTarget),
}

/// Literal equality filter applied to one column of a filled fact relation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FactColumnFilter {
    /// Column ordinal tested in the filled relation.
    pub column: ColumnNumber,
    /// Literal `TextId` values accepted for that column.
    pub literals: Box<[TextId]>,
}

/// Node-level witness domain instruction.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ScreenDomain {
    /// All nodes in the file's syntax tree.
    Any,
    /// Empty node set.
    Empty,
    /// All nodes that have a parent.
    HasParent,
    /// Nodes with a specific language kind code.
    Kind(KindBits),
    /// Nodes attached to their parent by a specific language field code.
    Field(FieldCode),
    /// Nodes whose projected word matches a literal spelling resolved via `ScreenFileServicePort::find`.
    Text(PatternText),
    /// Nodes whose projected word satisfies a compiled pattern.
    TextMatching {
        /// Pattern slot in `WitnessProgram`.
        pattern: PatternSlot,
        /// Whether the pattern must match.
        polarity: Polarity,
    },
    /// Nodes appearing as keys in a filled fact relation, optionally filtered by column literals.
    Fact {
        /// Fact slot in `WitnessProgram`.
        slot: FactSlot,
        /// Optional column literal filter using the lazy value-to-position index.
        filter: Option<FactColumnFilter>,
    },
    /// Nodes in a filled fact relation whose column satisfies a compiled pattern.
    FactMatching {
        /// Fact slot in `WitnessProgram`.
        slot: FactSlot,
        /// Column tested against the pattern.
        column: ColumnNumber,
        /// Pattern slot in `WitnessProgram`.
        pattern: PatternSlot,
        /// Whether the pattern must match.
        polarity: Polarity,
    },
    /// Nodes in a filled fact relation whose numeric or flag column satisfies `test`.
    FactScalar {
        /// Fact slot in `WitnessProgram`.
        slot: FactSlot,
        /// Column tested directly on raw numeric or flag cell words.
        column: ColumnNumber,
        /// Scalar numeric or boolean flag predicate.
        test: FactScalarTest,
    },
    /// Intersection of two node domains.
    Both {
        /// Left operand.
        left: DomainId,
        /// Right operand.
        right: DomainId,
    },
    /// Union of two node domains.
    Either {
        /// Left operand.
        left: DomainId,
        /// Right operand.
        right: DomainId,
    },
    /// Direct parents of nodes in the inner domain.
    Parents(DomainId),
    /// Direct children of nodes in the inner domain.
    Children(DomainId),
}

/// File-level witness need instruction.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ScreenNeed {
    /// Always satisfied.
    Any,
    /// Never satisfied.
    Empty,
    /// Satisfied when the referenced node domain is non-empty.
    Some(DomainId),
    /// Conjunction of two needs.
    Both {
        /// Left operand.
        left: NeedId,
        /// Right operand.
        right: NeedId,
    },
    /// Disjunction of two needs.
    Either {
        /// Left operand.
        left: NeedId,
        /// Right operand.
        right: NeedId,
    },
    /// Grouped multi-term associative conjunction or disjunction ordered by cost.
    Terms {
        /// Whether all terms or any term must hold.
        kind: ConjunctionKind,
        /// Ordered child needs.
        terms: Box<[NeedId]>,
    },
    /// File path matches a compiled pattern.
    PathMatches {
        /// Pattern slot in `WitnessProgram`.
        pattern: PatternSlot,
        /// Whether the pattern must match.
        polarity: Polarity,
    },
    /// At least one syntax word in the file matches a compiled pattern.
    SyntaxMatches {
        /// Pattern slot in `WitnessProgram`.
        pattern: PatternSlot,
        /// Whether the pattern must match.
        polarity: Polarity,
    },
    /// Filled fact relation has at least one row.
    RowExists(FactSlot),
    /// At least one row in a filled fact relation's word column satisfies a compiled pattern.
    FactColumnMatches {
        /// Fact slot in `WitnessProgram`.
        slot: FactSlot,
        /// Column ordinal scanned via `any_word` or lent reader.
        column: ColumnNumber,
        /// Pattern slot in `WitnessProgram`.
        pattern: PatternSlot,
        /// Whether the pattern must match.
        polarity: Polarity,
    },
    /// At least one row in a filled fact relation's numeric or flag column satisfies `test`.
    FactColumnScalar {
        /// Fact slot in `WitnessProgram`.
        slot: FactSlot,
        /// Column ordinal read directly from the lent reader.
        column: ColumnNumber,
        /// Scalar numeric or boolean flag predicate.
        test: FactScalarTest,
    },
    /// Sentinel recording a pattern slot whose bind validity is resolved during compaction.
    InvalidPattern(PatternSlot),
}

/// Metadata for one filled relation referenced by a [`WitnessProgram`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WitnessFact {
    /// Catalog relation identity.
    pub relation: Relation,
    /// Cost family assigned to this relation.
    pub family: WitnessFamily,
    /// Optional node-key column ordinal when this relation maps rows to tree positions.
    pub key_column: Option<ColumnNumber>,
    /// Whether the target language fills this relation.
    pub available: FactAvailability,
    /// Whether the relation can be absent for a file.
    pub absent: Presence,
    /// Whether this relation can back exact node certificates.
    pub exact: ExactEligibility,
}

/// Compiled lazy neighbor check replacing eager parent/child bitset materialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WitnessEdge {
    /// Candidate node set to test.
    pub candidates: DomainId,
    /// Neighbor target node set.
    pub targets: DomainId,
    /// Direction of edge traversal.
    pub direction: StepDirection,
    /// Direct walk mode.
    pub reach: ReachMode,
}

/// Certified exact-output proof attached to a witness root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootCertificate {
    /// Root index in `WitnessProgramState::roots`.
    pub root: RootIndex,
    /// Domain producing the exact set of anchor nodes.
    pub nodes: DomainId,
    /// Optional exclusion guard that must fail for the certificate to hold.
    pub guard: NeedId,
    /// Fact slots that must be complete for the certificate to hold.
    pub facts: Box<[FactSlot]>,
    /// Location columns emitted by this certified output.
    pub columns: Box<[LocationColumn]>,
}

/// Single-origin domain root tracked for a cut binding's crossing input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CrossingDomainRoot {
    /// Crossing input ordinal within the rule's frontier.
    pub input: InputNumber,
    /// Witness root index whose emptiness proves this origin domain is dead.
    pub root: RootIndex,
}

/// Prepared witness roots and metadata for one admitted binding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BindingWitnessPlan {
    /// Owning rule ordinal.
    pub rule: RuleOrdinal,
    /// Witness root indices checked for this binding.
    pub roots: Box<[RootIndex]>,
    /// Number of frontier crossings for a cut rule.
    pub crossing_count: Count,
    /// Single-origin domain roots for cut crossings.
    pub domain_roots: Box<[CrossingDomainRoot]>,
    /// Filled relations read by this binding.
    pub filled_reads: Box<[Relation]>,
    /// Whether this binding reads declared or hosted relations.
    pub has_late_reads: Presence,
}

/// A compiled witness program; opaque, so its layout stays private.
#[derive(Clone, Debug)]
pub struct WitnessProgram {
    /// Node-level witness domains indexed by [`DomainId`].
    pub(crate) domains: Vec<ScreenDomain>,
    /// File-level witness needs indexed by [`NeedId`].
    pub(crate) needs: Vec<ScreenNeed>,
    /// Filled relation metadata indexed by [`FactSlot`].
    pub(crate) facts: Vec<WitnessFact>,
    /// Compiled patterns indexed by [`PatternSlot`].
    pub(crate) patterns: Vec<CompiledPattern>,
    /// Prepared root need for each registered target, indexed by [`RootIndex`].
    pub(crate) roots: Vec<NeedId>,
    /// Certified exact outputs sorted by [`RootIndex`].
    pub(crate) exact: RootCertificates,
    /// Optional lazy neighbor edge per [`DomainId`].
    pub(crate) edges: Vec<Option<WitnessEdge>>,
    /// Whether each [`DomainId`] depends solely on syntax.
    pub(crate) syntax_only: Vec<SyntaxOnlyFlag>,
    /// Per-binding root plans keyed by [`BindingNumber`].
    pub(crate) by_binding: FxHashMap<BindingNumber, BindingWitnessPlan>,
    /// Scope tag identifying this compiled program in the worker's 4096-slot cache.
    pub(crate) scope_tag: ScopeTag,
}

/// Combined domain and need returned by evaluating a step's `Gate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GateWitness {
    /// Combined node domain.
    pub domain: DomainId,
    /// Combined file need.
    pub need: NeedId,
}

/// Reduced offer metadata for one catalog relation during compilation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetOffer {
    /// Whether the language fills this relation.
    pub available: FactAvailability,
    /// Whether macro expansions are included.
    pub expands: Expansions,
    /// Whether the relation can be absent from a file.
    pub absent: Presence,
}

/// Certified exact-output descriptors sorted and deduplicated by [`RootIndex`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RootCertificates(pub Vec<RootCertificate>);

impl core::ops::Deref for RootCertificates {
    type Target = Vec<RootCertificate>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for RootCertificates {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[RootCertificate]> for RootCertificates {
    fn as_ref(&self) -> &[RootCertificate] {
        &self.0
    }
}

impl From<Vec<RootCertificate>> for RootCertificates {
    fn from(value: Vec<RootCertificate>) -> Self {
        Self(value)
    }
}

impl PartialEq<Vec<RootCertificate>> for RootCertificates {
    fn eq(&self, other: &Vec<RootCertificate>) -> bool {
        self.0 == *other
    }
}

impl PartialEq<[RootCertificate]> for RootCertificates {
    fn eq(&self, other: &[RootCertificate]) -> bool {
        self.0.as_slice() == other
    }
}

impl IntoIterator for RootCertificates {
    type Item = RootCertificate;
    type IntoIter = std::vec::IntoIter<RootCertificate>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a RootCertificates {
    type Item = &'a RootCertificate;
    type IntoIter = core::slice::Iter<'a, RootCertificate>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut RootCertificates {
    type Item = &'a mut RootCertificate;
    type IntoIter = core::slice::IterMut<'a, RootCertificate>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

/// Offered availability, expansions, and absence per catalog relation.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TargetOffers(pub FxHashMap<Relation, TargetOffer>);

impl core::ops::Deref for TargetOffers {
    type Target = FxHashMap<Relation, TargetOffer>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for TargetOffers {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<FxHashMap<Relation, TargetOffer>> for TargetOffers {
    fn from(value: FxHashMap<Relation, TargetOffer>) -> Self {
        Self(value)
    }
}

impl FromIterator<(Relation, TargetOffer)> for TargetOffers {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = (Relation, TargetOffer)>,
    {
        Self(iter.into_iter().collect())
    }
}

/// Target relation-offer and vocabulary summary passed into the witness compiler.
#[derive(Debug)]
pub struct CompileTarget {
    /// Offered availability, expansions, and absence per catalog relation.
    pub offers: TargetOffers,
    /// Grammar kind names mapped to their `KindBits` codes for this target language.
    pub kinds: FxHashMap<PatternText, KindBits>,
    /// Grammar field names mapped to their `FieldCode`s for this target language.
    pub fields: FxHashMap<PatternText, FieldCode>,
}

/// Compiled fault-free emptiness guard for a deferred RHS subgraph (such as `Antijoin` right).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuardWitness {
    /// File-level witness need whose emptiness proves the RHS produces 0 rows without faulting.
    pub need: NeedId,
    /// Additional catalog fact slots read on clean sibling branches that must be complete for certification.
    pub extra_facts: Box<[FactSlot]>,
}

/// Intermediate exact-row provenance for one prepared node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExactRowState {
    /// Node domain equal to this step's exact anchor positions.
    pub nodes: DomainId,
    /// Optional exclusion guard that must fail for this exact set to hold.
    pub guard: NeedId,
    /// Additional catalog fact slots required complete for guarded certification.
    pub extra_facts: Box<[FactSlot]>,
    /// Per-column location provenance in output column order (shared across memo clones).
    pub columns: Arc<[ExactColumn]>,
    /// Whether any non-location column is still present in the row.
    pub derivation: RowDerivation,
}

/// Output column pair `(parent, child)` carried by an own-tree `syntax-child` edge node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeColumns {
    /// Column holding the parent node position.
    pub parent: ColumnNumber,
    /// Column holding the child node position.
    pub child: ColumnNumber,
}

/// Compiled node summary combining its node domain, file need, and optional exact row.
#[derive(Clone, Debug)]
pub struct NodeWitness {
    /// Node domain characterizing surviving tree anchors.
    pub(crate) domain: DomainId,
    /// Output column described by `domain`, when known.
    pub(crate) domain_column: Option<ColumnNumber>,
    /// Own-tree `(parent, child)` column pair when this node carries direct `syntax-child` edges.
    pub(crate) edge_columns: Option<EdgeColumns>,
    /// File need that must hold for this step to emit any row.
    pub(crate) need: NeedId,
    /// Optional exact row provenance for certificate generation.
    pub(crate) exact: Option<ExactRowState>,
    /// Optional fact slot when this step directly reflects a filled relation.
    pub(crate) fact_slot: Option<FactSlot>,
}

/// Pure data inputs shared across a single compilation pass (zero collaborators).
#[derive(Clone, Copy, Debug)]
pub struct CompileInput<'a> {
    /// Loaded programs (provides `FrozenDictionary` spellings).
    pub loaded: &'a Programs,
    /// Merged prepared program.
    pub plan: &'a PreparedProgram,
    /// Target relation offers.
    pub target: &'a CompileTarget,
}

/// Pure per-compilation mutable state passed into [`crate::screen::concepts::compile::interface::CompileServicePort`] methods.
#[derive(Debug)]
pub struct CompileState {
    /// Program being built.
    pub(crate) program: WitnessProgram,
    /// Map from catalog `Relation` to `FactSlot`.
    pub(crate) fact_by_relation: FxHashMap<Relation, FactSlot>,
    /// Deduplication map from `PatternKey` to `PatternSlot` within this program.
    pub(crate) pattern_by_key: FxHashMap<PatternKey, PatternSlot>,
    /// Memoized node compilation results by `PlanNodeId`.
    pub(crate) nodes: FxHashMap<PlanNodeId, NodeWitness>,
    /// Memoized fault-safe emptiness guards for deferred `Antijoin` RHS subgraphs.
    pub(crate) guard_memo: FxHashMap<PlanNodeId, Option<GuardWitness>>,
}

/// Borrowed immutable inputs for bottom-up rule clause collection.
#[derive(Clone, Copy)]
pub struct ClauseCollectionInput<'a> {
    /// Prepared rule plan being walked.
    pub plan: &'a PreparedProgram,
    /// Dictionary resolving symbol `TextId`s.
    pub symbols: &'a FrozenDictionary,
    /// Target relation offers controlling own-tree coverage.
    pub offers: &'a FxHashMap<Relation, TargetOffer>,
    /// Language-declared source-word columns.
    pub word_columns: &'a [DeclaredColumn],
}

/// Parameters for projecting an input's [`ExactRowState`] across a `Select` or guarded `Antijoin`.
#[derive(Debug)]
pub struct ExactProjectionSpec<'a> {
    /// Plan node performing the projection.
    pub node: PlanNodeId,
    /// Surviving input ordinal supplying projected columns.
    pub kept_input: InputNumber,
    /// Upstream exact row state of `kept_input`.
    pub parent_row: &'a ExactRowState,
    /// Output node domain proving exact anchor positions.
    pub out_domain: DomainId,
    /// Guard need that must evaluate empty for the certificate to hold.
    pub guard: NeedId,
    /// Additional catalog fact slots required complete for guarded certification.
    pub extra_facts: Box<[FactSlot]>,
    /// Whether output columns must contain a depth-0 node identity column (`LocationColumn::Node`).
    pub require_node_id: Presence,
}

/// Fact slots needed for the certified nodes and the root guard.
pub(crate) struct CertificateFacts(pub Vec<FactSlot>);

/// Injected preparation collaborators retained by [`super::service::CompileService`].
pub(super) struct CompilePolicies<C, A, Desc, I> {
    /// Owned pattern compiler and shared pattern memo.
    pub(super) patterns: C,
    /// Provenance analysis selected by the screen composition root.
    pub(super) exact: A,
    /// Owned relation description lookup.
    pub(super) description: Desc,
    /// Records only the actual compilation pass.
    pub(super) instruments: I,
}

/// Crate-internal wrapper for interning a private [`ScreenNeed`] into a [`NeedId`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct InternedNeed(pub(super) NeedId);

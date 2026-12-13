//! Column provenance, clause extraction and exact row proofs.
use super::types::{
    CollectedClauses, ColumnProvenance, DomainColumnAlignment, ExactField, FactKeyColumn,
    SourceColumnInfo,
};
use crate::screen::concepts::clauses::types::{
    CachedRequirementLookup, ClauseBinding, DerivedRequirements, RawClause,
};
use crate::screen::concepts::compile::types::{
    ClauseCollectionInput, DomainId, ExactProjectionSpec, ExactRowState, FactSlot, NeedId,
    RootCertificate, RootIndex, TargetOffer, WitnessProgram,
};
use crate::screen::types::{ScreenRequirements, ScreenTarget};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::Spelling;
use ryo_operators::{
    BoundSource, InputNumber, OperatorName, PlanNodeId, PreparedProgram, RuleOrdinal,
};
use ryo_programs::{BoundPrograms, Programs};
use ryo_relations::{Expansions, FactForm, Relation, RowScope, TreeCoverage, TreeReading};
use ryo_symbols::FrozenDictionary;
use ryo_table::{CellKind, ColumnName, ColumnNumber};

/// Scope and fact form used to decide which relations to fill.
pub trait RelationFacts {
    /// Returns the row scope of `relation`.
    #[must_use = "Inspect RowScope to separate file-scoped facts from project-scoped facts."]
    fn scope_of(&self, relation: Relation) -> RowScope;
    /// Returns the fact form of `relation`.
    #[must_use = "Inspect FactForm to check key columns and filled-relation eligibility."]
    fn fact_form(&self, relation: Relation) -> FactForm;
}

/// Operator names and relation properties used during compilation.
pub trait SourceMetadata: RelationFacts {
    /// Resolves the [`OperatorName`] of `call` via the owned `OperatorCatalog`.
    #[must_use = "Inspect the resolved OperatorName to dispatch exact-row or guard logic."]
    fn operator_name(&self, call: &ryo_operators::OperatorCall) -> OperatorName;
    /// Reports whether `relation` covers the file's own syntax tree under `expands`.
    #[must_use = "Inspect TreeCoverage before attaching exact or source-text witnesses."]
    fn covers_own_tree(&self, relation: Relation, expands: Expansions) -> TreeCoverage;
    /// Returns the tree reading form of `relation`.
    #[must_use = "Inspect TreeReading to classify syntax nodes, edges, or token links."]
    fn tree_reading(&self, relation: Relation) -> TreeReading;
    /// Resolves the physical key column ordinal for a keyed filled relation, when present.
    #[must_use = "Store the key column ordinal on WitnessFact for node-domain evaluation."]
    fn key_column_for(&self, relation: Relation, form: FactForm) -> FactKeyColumn;
}

/// Resolution of logical input columns and their tree origins.
pub(crate) trait ColumnAnalysis: PhysicalColumn + ClassifyField {
    /// Resolves a column named `name` on `source`, returning its logical column ordinal and [`CellKind`].
    #[must_use = "Use the resolved SourceColumnInfo for Select condition witness analysis."]
    fn find_source_column(
        &self,
        plan: &PreparedProgram,
        source: &BoundSource,
        name: &ColumnName,
    ) -> Option<SourceColumnInfo>;
    /// Reads the cell kind of `column` from `source`'s input shape rather than the consumer's output shape.
    #[must_use = "Use the input column's CellKind to classify path versus text tests."]
    fn input_column_kind(
        &self,
        plan: &PreparedProgram,
        source: &BoundSource,
        column: ColumnNumber,
    ) -> Option<CellKind>;
    /// Traces `(input, column)` of `node` through `ColumnOrigin` to prove source-text or fact origin.
    #[must_use = "Inspect ColumnProvenance before attaching text or fact witnesses."]
    fn trace_column_provenance(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        input: InputNumber,
        column: ColumnNumber,
        offers: &FxHashMap<Relation, TargetOffer>,
    ) -> ColumnProvenance;
    /// Checks whether `test_column` and `domain_column` on `(node, input)` trace along the exact
    /// same upstream branch path to the same own-tree node or edge row.
    #[must_use = "Verify DomainColumnAlignment before intersecting a tree StepTest domain into gate.domain."]
    fn domain_column_alignment(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        input: InputNumber,
        test_column: ColumnNumber,
        domain_column: Option<ColumnNumber>,
        offers: &FxHashMap<Relation, TargetOffer>,
    ) -> DomainColumnAlignment;
}

/// Rule-level clause collection and caching.
pub(crate) trait RuleClauses: WordClauses {
    /// Looks up or computes file requirements for `rule` under `target` using a per-program lock.
    fn cached_rule_requirements(
        &self,
        cache: &ScreenRequirements,
        programs: &Programs,
        rule: RuleOrdinal,
        target: ScreenTarget<'_>,
    ) -> CachedRequirementLookup;
    /// Walks a rule's own prepared graph to derive conjunctive/disjunctive shape and word clauses.
    fn collect_rule_clauses(
        &self,
        ctx: ClauseCollectionInput<'_>,
        node: PlanNodeId,
        memo: &mut FxHashMap<PlanNodeId, CollectedClauses>,
        active: &mut FxHashSet<PlanNodeId>,
    ) -> CollectedClauses;
}

/// Prerequisites for admitted bindings.
pub(crate) trait BindingRequirements: RuleClauses {
    /// Derives and caches unbound prerequisite clauses for all admitted bindings.
    #[must_use = "Pass the derived requirements into bind_clause_atoms to intern clause atoms."]
    fn derive_binding_requirements(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[ClauseBinding],
        target: ScreenTarget<'_>,
    ) -> DerivedRequirements;
}

/// Exact row proofs at leaves and identity-preserving steps.
pub(crate) trait ExactRows {
    /// Derives an initial [`ExactRowState`] for a direct `BoundSource::Tree` or unique-key
    /// `BoundSource::Catalog` leaf using the source's own input columns (not the consumer's output shape).
    #[must_use = "Attach the derived source ExactRowState to the leaf NodeWitness."]
    fn source_exact_row(
        &self,
        source: &BoundSource,
        node_domain: DomainId,
        program: &WitnessProgram,
    ) -> Option<ExactRowState>;
    /// Propagates exact row provenance across one identity-preserving prepared step.
    #[must_use = "Store the propagated exact row when the step preserves exact node identity."]
    fn propagate_exact_row(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        node_domain: DomainId,
        input_rows: &[Option<&ExactRowState>],
    ) -> Option<ExactRowState>;
}

/// Project exact source rows through a prepared plan.
pub(crate) trait ProjectExact {
    /// Projects exact row columns from a single surviving input side (`kept_input`) through
    /// `node`'s `summary.columns`, rejecting if any `Location` column would come from another input
    /// or if a strict subset projection omits a depth-0 node identity column.
    #[must_use = "Store the projected ExactRowState when Select or Antijoin preserves exact node identity."]
    fn project_exact_from_input(
        &self,
        plan: &PreparedProgram,
        spec: ExactProjectionSpec<'_>,
    ) -> Option<ExactRowState>;
    /// Projects exact row columns across a 2-source `SameNode` inner join where both inputs are
    /// keyed by the same depth-0 node (`input0[col0] == input1[col1]`), preserving columns from
    /// either side (e.g. `edge.parent` at depth 1 alongside `node.(id, file, span)` at depth 0).
    #[must_use = "Store the projected ExactRowState when a SameNode join preserves exact node identity."]
    fn project_exact_same_node(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        inputs: [&ExactRowState; 2],
        out_domain: DomainId,
        guard: NeedId,
        extra_facts: Box<[FactSlot]>,
    ) -> Option<ExactRowState>;
}

/// Derive word clauses from literals in the program dictionary.
pub(crate) trait WordClauses {
    /// Builds one word clause from `GlobAny` `literals` using `spelling`, allowing prefix `*`/`?`
    /// wildcards ahead of the final separator for `Spelling::LastSegment` when the last segment is exact.
    fn plain_spelled_clause(
        &self,
        symbols: &FrozenDictionary,
        literals: &[ryo_symbols::TextId],
        spelling: Spelling,
    ) -> Option<RawClause>;
    /// Builds one word clause from `EndsWith` `literals` for a `Spelling::LastSegment(sep)` column
    /// when every suffix literal contains `sep` followed by a non-empty last segment.
    fn ends_with_last_segment_clause(
        &self,
        symbols: &FrozenDictionary,
        literals: &[ryo_symbols::TextId],
        sep: ryo_language::SegmentSeparator,
    ) -> Option<RawClause>;
}

/// Map projected column numbers to tree columns.
pub(crate) trait PhysicalColumn {
    /// Maps a projected tree column ordinal to its physical native column ordinal.
    #[must_use = "Use the physical column ordinal to check native tree column identity."]
    fn physical_column(
        &self,
        columns: &[ColumnNumber],
        column: ColumnNumber,
    ) -> Option<ColumnNumber>;
}

/// Classify a table column for exact projection.
pub(crate) trait ClassifyField {
    /// Maps a table `CellKind` to its [`ExactField`] when unambiguous.
    #[must_use = "Inspect the ExactField to classify an output column for exact certification."]
    fn field_from_kind(&self, kind: CellKind) -> ExactField;
}

/// Analyze a prepared binding and certify the roots that can emit directly from witnesses.
pub(crate) trait ExactAnalysis:
    SourceMetadata + ColumnAnalysis + ExactRows + BindingRequirements + ProjectExact
{
    /// Finalizes a [`RootCertificate`] if `row` certifies pure depth-zero location columns.
    #[must_use = "Attach the RootCertificate to WitnessProgram::exact when proved."]
    fn build_certificate(
        &self,
        program: &WitnessProgram,
        root: RootIndex,
        row: &ExactRowState,
    ) -> Option<RootCertificate>;
}

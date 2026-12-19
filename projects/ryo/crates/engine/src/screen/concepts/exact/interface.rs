//! Column provenance, clause extraction and exact row proofs.
use super::types::{
    ColumnProvenance, DomainColumnAlignment, FactKeyColumn, NodeColumnAnchor, Proof,
    SourceColumnInfo,
};
use crate::screen::concepts::clauses::types::{ClauseBinding, DerivedRequirements};
use crate::screen::concepts::compile::types::{
    DomainId, ExactProjectionSpec, ExactRowState, FactSlot, NeedId, RootCertificate, RootIndex,
    TargetOffer, WitnessProgram,
};
use crate::screen::types::{ScreenRequirements, ScreenTarget};
use rustc_hash::FxHashMap;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::prepare::types::BoundSource;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::steps::types::PlanNodeId;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::{
    Expansions, FactForm, Relation, RowScope, TreeCoverage, TreeReading,
};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, ColumnName};

/// Scope and fact form used to decide which relations to fill.
pub trait RelationFactsServicePort {
    /// Returns the row scope of `relation`.
    #[must_use = "Inspect RowScope to separate file-scoped facts from project-scoped facts."]
    fn scope_of(&self, relation: Relation) -> RowScope;
    /// Returns the fact form of `relation`.
    #[must_use = "Inspect FactForm to check key columns and filled-relation eligibility."]
    fn fact_form(&self, relation: Relation) -> FactForm;
}

/// Operator names and relation properties used during compilation.
pub trait SourceMetadataServicePort: RelationFactsServicePort {
    /// Resolves the [`OperatorName`] of `call` via the owned `OperatorCatalog`.
    #[must_use = "Inspect the resolved OperatorName to dispatch exact-row or guard logic."]
    fn operator_name(&self, call: &OperatorCall) -> OperatorName;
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
pub trait ColumnAnalysisServicePort {
    /// Resolves a column named `name` on `source`, returning its logical column ordinal and [`CellKind`].
    #[must_use = "Use the resolved SourceColumnInfo for Select condition witness analysis."]
    fn find_source_column(
        &self,
        plan: &PreparedProgram,
        source: &BoundSource,
        name: &ColumnName,
    ) -> Proof<SourceColumnInfo>;
    /// Reads the cell kind of `column` from `source`'s input shape rather than the consumer's output shape.
    #[must_use = "Use the input column's CellKind to classify path versus text tests."]
    fn input_column_kind(
        &self,
        plan: &PreparedProgram,
        source: &BoundSource,
        column: ColumnNumber,
    ) -> Proof<CellKind>;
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
    /// Checks whether `test_column` and `anchor` (`domain` or own-tree `Elements` fallback `anchor`)
    /// on `(node, input)` trace along the exact same upstream branch path to the same own-tree row.
    #[must_use = "Verify DomainColumnAlignment before intersecting a tree StepTest domain into gate.domain."]
    fn domain_column_alignment(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        input: InputNumber,
        test_column: ColumnNumber,
        anchor: NodeColumnAnchor,
        offers: &FxHashMap<Relation, TargetOffer>,
    ) -> DomainColumnAlignment;
}

/// Prerequisites for admitted bindings derived using a bound identifier classifier.
pub trait BindingRequirementsServicePort {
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
pub trait ExactRowsServicePort {
    /// Derives an initial [`ExactRowState`] for a direct `BoundSource::Tree` or unique-key
    /// `BoundSource::Catalog` leaf using the source's own input columns (not the consumer's output shape).
    #[must_use = "Attach the derived source ExactRowState to the leaf NodeWitness."]
    fn source_exact_row(
        &self,
        source: &BoundSource,
        node_domain: DomainId,
        program: &WitnessProgram,
    ) -> Proof<ExactRowState>;
    /// Propagates exact row provenance across one identity-preserving prepared step.
    #[must_use = "Store the propagated exact row when the step preserves exact node identity."]
    fn propagate_exact_row(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        node_domain: DomainId,
        input_rows: &[&ExactRowState],
    ) -> Proof<ExactRowState>;
}

/// Project exact source rows through a prepared plan.
pub trait ProjectExactServicePort {
    /// Projects exact row columns from a single surviving input side (`kept_input`) through
    /// `node`'s `summary.columns`, rejecting if any `Location` column would come from another input
    /// or if a strict subset projection omits a depth-0 node identity column.
    #[must_use = "Store the projected ExactRowState when Select or Antijoin preserves exact node identity."]
    fn project_exact_from_input(
        &self,
        plan: &PreparedProgram,
        spec: ExactProjectionSpec<'_>,
    ) -> Proof<ExactRowState>;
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
    ) -> Proof<ExactRowState>;
}

/// Analyze a prepared binding and certify the roots that can emit directly from witnesses.
pub trait ExactServicePort:
    SourceMetadataServicePort
    + ColumnAnalysisServicePort
    + ExactRowsServicePort
    + ProjectExactServicePort
{
    /// Bind the target language's identifier classifier before deriving binding requirements.
    type Requirements<'a, W>: From<(&'a Self, &'a W)> + BindingRequirementsServicePort
    where
        Self: 'a,
        W: SourceWordsServicePort + 'a;
    /// Finalizes a [`RootCertificate`] if `row` certifies pure depth-zero location columns.
    #[must_use = "Attach the RootCertificate to WitnessProgram::exact when proved."]
    fn build_certificate(
        &self,
        program: &WitnessProgram,
        root: RootIndex,
        row: &ExactRowState,
    ) -> Proof<RootCertificate>;
}

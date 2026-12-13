//! Exercise exact policy substitution through the production screen.

use crate::screen::concepts::clauses::types::{ClauseBinding, DerivedRequirements};
use crate::screen::concepts::compile::types::{
    DomainId, ExactProjectionSpec, ExactRowState, FactSlot, NeedId, RootCertificate, RootIndex,
    TargetOffer, WitnessProgram,
};
use crate::screen::concepts::exact::types::{
    ColumnProvenance, DomainColumnAlignment, FactKeyColumn, Proof, SourceColumnInfo,
};
use crate::screen::types::{ScreenRequirements, ScreenTarget};
use rustc_hash::FxHashMap;
use ryo_operators::{BoundSource, InputNumber, OperatorName, PlanNodeId, PreparedProgram};
use ryo_programs::{BoundPrograms, Programs};
use ryo_relations::{Expansions, FactForm, Relation, RowScope, TreeCoverage, TreeReading};
use ryo_table::{CellKind, ColumnName, ColumnNumber};

use crate::screen::concepts::exact::interface::{
    BindingRequirements, ColumnAnalysis, ExactAnalysis, ExactRows, ProjectExact, RelationFacts,
    SourceMetadata,
};

/// Analyze the plan normally, but require evaluation even for a proven root.
pub(super) struct EvaluateAll<A>(pub(super) A);

impl<A: RelationFacts> RelationFacts for EvaluateAll<A> {
    fn scope_of(&self, relation: Relation) -> RowScope {
        self.0.scope_of(relation)
    }
    fn fact_form(&self, relation: Relation) -> FactForm {
        self.0.fact_form(relation)
    }
}
impl<A: SourceMetadata> SourceMetadata for EvaluateAll<A> {
    fn operator_name(&self, call: &ryo_operators::OperatorCall) -> OperatorName {
        self.0.operator_name(call)
    }
    fn covers_own_tree(&self, relation: Relation, expands: Expansions) -> TreeCoverage {
        self.0.covers_own_tree(relation, expands)
    }
    fn tree_reading(&self, relation: Relation) -> TreeReading {
        self.0.tree_reading(relation)
    }
    fn key_column_for(&self, relation: Relation, form: FactForm) -> FactKeyColumn {
        self.0.key_column_for(relation, form)
    }
}
impl<A: ColumnAnalysis> ColumnAnalysis for EvaluateAll<A> {
    fn find_source_column(
        &self,
        plan: &PreparedProgram,
        source: &BoundSource,
        name: &ColumnName,
    ) -> Proof<SourceColumnInfo> {
        self.0.find_source_column(plan, source, name)
    }
    fn input_column_kind(
        &self,
        plan: &PreparedProgram,
        source: &BoundSource,
        column: ColumnNumber,
    ) -> Proof<CellKind> {
        self.0.input_column_kind(plan, source, column)
    }
    fn trace_column_provenance(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        input: InputNumber,
        column: ColumnNumber,
        offers: &FxHashMap<Relation, TargetOffer>,
    ) -> ColumnProvenance {
        self.0
            .trace_column_provenance(plan, node, input, column, offers)
    }
    fn domain_column_alignment(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        input: InputNumber,
        test_column: ColumnNumber,
        domain_column: ColumnNumber,
        offers: &FxHashMap<Relation, TargetOffer>,
    ) -> DomainColumnAlignment {
        self.0
            .domain_column_alignment(plan, node, input, test_column, domain_column, offers)
    }
}
impl<A: BindingRequirements> BindingRequirements for EvaluateAll<A> {
    fn derive_binding_requirements(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[ClauseBinding],
        target: ScreenTarget<'_>,
    ) -> DerivedRequirements {
        self.0
            .derive_binding_requirements(programs, requirements, bound, admitted, target)
    }
}
impl<A: ExactRows> ExactRows for EvaluateAll<A> {
    fn source_exact_row(
        &self,
        source: &BoundSource,
        node_domain: DomainId,
        program: &WitnessProgram,
    ) -> Proof<ExactRowState> {
        self.0.source_exact_row(source, node_domain, program)
    }
    fn propagate_exact_row(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        node_domain: DomainId,
        input_rows: &[&ExactRowState],
    ) -> Proof<ExactRowState> {
        self.0
            .propagate_exact_row(plan, node, node_domain, input_rows)
    }
}
impl<A: ProjectExact> ProjectExact for EvaluateAll<A> {
    fn project_exact_from_input(
        &self,
        plan: &PreparedProgram,
        spec: ExactProjectionSpec<'_>,
    ) -> Proof<ExactRowState> {
        self.0.project_exact_from_input(plan, spec)
    }
    fn project_exact_same_node(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        inputs: [&ExactRowState; 2],
        out_domain: DomainId,
        guard: NeedId,
        extra_facts: Box<[FactSlot]>,
    ) -> Proof<ExactRowState> {
        self.0
            .project_exact_same_node(plan, node, inputs, out_domain, guard, extra_facts)
    }
}
impl<A: ExactAnalysis> ExactAnalysis for EvaluateAll<A> {
    fn build_certificate(
        &self,
        program: &WitnessProgram,
        root: RootIndex,
        row: &ExactRowState,
    ) -> Proof<RootCertificate> {
        // Require valid evidence here. Missing evidence would not demonstrate substitution.
        assert!(matches!(
            self.0.build_certificate(program, root, row),
            Proof::Proven(_)
        ));
        Proof::Unproven
    }
}

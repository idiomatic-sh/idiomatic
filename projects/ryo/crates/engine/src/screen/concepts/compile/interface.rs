//! Compile witness programs and collect their required inputs.
use super::types::{
    CompileInput, CompileState, CompileTarget, NodeWitness, ScopeTag, WitnessProgram,
};
use crate::screen::concepts::clauses::types::{ClauseBinding, DerivedRequirements};
use crate::screen::concepts::exact::interface::{ExactServicePort, RelationFactsServicePort};
use crate::screen::concepts::roots::types::AdmittedBinding;
use crate::screen::types::{ScreenRequirements, ScreenTarget};
use ryo_operators::steps::types::PlanNodeId;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_tree::tree_read::types::Presence;
/// Caller-selected compilation policy for one screening scope.
pub trait CompileServicePort: Send + Sync {
    /// Metadata suffices to decide provider eligibility. Full compilation also needs provenance.
    type Analysis: RelationFactsServicePort;
    /// Reports whether `relation` is a file-scoped provider-filled relation to ask before checks.
    #[must_use = "Include eligible provider-filled relations in asked_first."]
    fn is_provider_filled_for_file(&self, relation: Relation) -> Presence;
    /// Derives and caches unbound prerequisite clauses for all admitted bindings.
    #[must_use = "Pass the derived requirements into bind_clause_atoms to build the ClauseTable."]
    fn derive_binding_requirements(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[ClauseBinding],
        target: ScreenTarget<'_>,
    ) -> DerivedRequirements
    where
        Self::Analysis: ExactServicePort;
    /// Compiles one `PlanNodeId` in the merged `PreparedProgram` bottom-up.
    fn compile_node(
        &self,
        state: &mut CompileState,
        input: CompileInput<'_>,
        node: PlanNodeId,
    ) -> NodeWitness
    where
        Self::Analysis: ExactServicePort;
    /// Compiles all admitted bindings into a [`WitnessProgram`] seeded with `scope_tag`.
    #[must_use = "Arrange, finalize certificates, and store the compiled WitnessProgram in Screens."]
    fn compile_witness_roots(
        &self,
        programs: &Programs,
        bound: &BoundPrograms,
        admitted: &[AdmittedBinding],
        target: &CompileTarget,
        scope_tag: ScopeTag,
    ) -> WitnessProgram
    where
        Self::Analysis: ExactServicePort;
    /// Collects the ordered set of provider-filled file relations referenced by `program.roots`
    /// and present on at least one admitted binding's gate-required path (never tail-only RHS).
    #[must_use = "Store the asked_first relations on Screens for pre-checks provider filling."]
    fn collect_asked_first(
        &self,
        program: &WitnessProgram,
        bound: &BoundPrograms,
        admitted: &[AdmittedBinding],
    ) -> Box<[Relation]>
    where
        Self::Analysis: ExactServicePort;
}

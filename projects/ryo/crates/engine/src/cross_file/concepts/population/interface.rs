//! Construct per-file project tables from the selected rules and available language support.
use crate::cross_file::interface::PopulationReachServicePort;
use crate::cross_file::types::ProjectInputs;
use crate::project_tables::interface::ProjectTablesServicePort;
use instrumentation::Instruments;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_tree::tree_read::types::Presence;

/// Plan and populate the project relations required by a run.
pub trait PopulationServicePort {
    /// Configured project handles shared with the cross-file coordinator.
    type Sources;
    /// Lend the exact sources used by this population service.
    fn sources(&self) -> &Self::Sources;
    /// Tables retained for the file visits of this run.
    type Population: ProjectTablesServicePort<Self::Instruments> + PopulationReachServicePort;
    /// Instruments used by the population and its dictionaries.
    type Instruments: Instruments;

    /// Lend the ordered entry observer for this request.
    type Session<'a, O>: From<(&'a Self, &'a O)> + PopulationReadServicePort<Self::Population>
    where
        Self: 'a,
        O: FileProject + 'a;
    /// Check whether all answering languages can resolve these relations per file.
    fn supports_in_visit(&self, inventory: &[FilePath], in_visit: &[Relation]) -> Presence;
}

/// Construct one per-file project population.
pub trait PopulationReadServicePort<P> {
    /// Build tables for the selected rule ordinals.
    fn build_project_population(
        self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: &ProjectInputs<'_>,
    ) -> P;
}

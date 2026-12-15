//! Construct per-file project tables from the selected rules and available language support.
use crate::cross_file::types::ProjectInputs;
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use instrumentation::Instruments;
use ryo_language::{FilePath, FileProject};
use ryo_operators::RuleOrdinal;
use ryo_programs::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_tree::tree_read::types::Presence;

/// Plan and populate the project relations required by a run.
pub trait PopulationServicePort {
    /// Configured project handles shared with the cross-file coordinator.
    type Sources;
    /// Lend the exact sources used by this population service.
    fn sources(&self) -> &Self::Sources;
    /// Tables retained for the file visits of this run.
    type Population: ProjectTables<Self::Instruments>;
    /// Instruments used by the population and its dictionaries.
    type Instruments: Instruments;

    /// Build tables for the selected rule ordinals.
    fn build_project_population<O>(
        &self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: &ProjectInputs<'_, O>,
    ) -> Self::Population
    where
        O: FileProject;

    /// Check whether all answering languages can resolve these relations per file.
    fn supports_in_visit(&self, inventory: &[FilePath], in_visit: &[Relation]) -> Presence;
}

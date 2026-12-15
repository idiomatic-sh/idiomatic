//! Construct per-file project tables from the selected rules and available language support.

use crate::cross_file::types::ProjectInputs;
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use ryo_language::{FilePath, FileProject};
use ryo_operators::RuleOrdinal;
use ryo_programs::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_tree::tree_read::types::Presence;

/// Bind the per-file project population builder to the coordinator's collaborators.
pub trait PopulationFactory<SharedParts> {
    /// Builder retained by the coordinator across runs.
    type Builder: BuildPopulation;

    /// Bind the shared language, tables and projection services once.
    fn create(self, inputs: SharedParts) -> Self::Builder;
}

/// Plan and populate the project relations required by a run.
pub trait BuildPopulation {
    /// Tables retained for the file visits of this run.
    type Population: ProjectTables<Self::Instruments>;
    /// Instruments used by the population and its dictionaries.
    type Instruments: instrumentation::Instruments;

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

//! Construct per-file project tables from the selected rules and available language support.
use super::types::{PopulationBuild, PopulationCatalog, PopulationStaging, RuleProjectRelations};
use crate::cross_file::interface::PopulationReachServicePort;
use crate::cross_file::types::{ProjectInputs, ProjectReach};
use crate::project_tables::interface::ProjectTablesServicePort;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;

/// Plan and populate the project relations required by a run.
pub trait PopulationServicePort {
    /// Configured project handles shared with the cross-file coordinator.
    type Sources;
    /// Lend the exact sources used by this population service.
    fn sources(&self) -> &Self::Sources;
    /// Packed table block type retained by per-file slices.
    type Packed: Send + Sync + 'static;
    /// Linked language project engine used for in-visit reads.
    type Project: LinkedServicePort;
    /// Tables retained for the file visits of this run.
    type Population: ProjectTablesServicePort<Self::Instruments> + PopulationReachServicePort;
    /// Instruments used by the population and its dictionaries.
    type Instruments: Instruments;
    /// Lend the instrumentation observer configured on this service.
    fn instruments(&self) -> &Self::Instruments;

    /// Lend the ordered entry observer for this request.
    type Session<'a, O>: From<(&'a Self, &'a O)>
        + PopulationReadServicePort<Population = Self::Population>
    where
        Self: 'a,
        O: FileProject + 'a;
    /// Lend the observer and packing store to the current ordered relation set.
    type Layout<'a, O, S>: From<(&'a Self, (&'a O, &'a mut S))> + PopulationLayoutServicePort<S>
    where
        Self: 'a,
        O: FileProject + 'a,
        S: Tables + 'a;
    /// Check whether all answering languages can resolve these relations per file.
    fn supports_in_visit(&self, inventory: &[FilePath], in_visit: &[Relation]) -> Presence;
    /// Capture relation names and column kinds from the injected catalog.
    fn snapshot_catalog(&self) -> PopulationCatalog;
    /// Resolve each selected rule's ordered, deduplicated project-scope catalog relations.
    fn selected_project_relations(
        &self,
        programs: &Programs,
        selected: &[RuleOrdinal],
    ) -> Vec<RuleProjectRelations>;
    /// Finalize built per-file parts and reachability into an owned project population handle.
    fn finish_population(
        &self,
        inputs: &ProjectInputs<'_>,
        reach: FxHashMap<RuleOrdinal, ProjectReach>,
        build: PopulationStaging<Self::Packed>,
        catalog: PopulationCatalog,
    ) -> Self::Population;
}

/// Construct one per-file project population.
pub trait PopulationReadServicePort {
    /// Owned project population handle returned by this read session.
    type Population;
    /// Build tables for the selected rule ordinals.
    fn build_project_population(
        self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: &ProjectInputs<'_>,
    ) -> Self::Population;
}

/// Classify one ordered set and retain only complete, file-local layouts.
pub trait PopulationLayoutServicePort<S: Tables> {
    /// Record the parts required for per-file reads if every relation is sliceable.
    fn evaluate_relation_set(
        self,
        inputs: &ProjectInputs<'_>,
        rels: &[Relation],
        build: &mut PopulationBuild<S::Packed>,
    ) -> ProjectReach;
}

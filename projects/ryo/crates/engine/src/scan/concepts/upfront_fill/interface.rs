//! Establish group demand and populate its shared relations.
use super::types::{FillStage, UpfrontFillContext};
use crate::file_visit::types::{
    FrozenScan, GroupKey, GroupWorkerState, PreparedGroup, UpfrontRelationIndex,
};
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::scan::concepts::file_inputs::interface::FileInputsServicePort;
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::concepts::screening_pass::types::FileLend;
use crate::scan::types::LanguageWalkSnapshot;
use crate::screen::types::Verdict;
use instrumentation::Instruments;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::run::interface::RunServicePort;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::bind::types::BoundPrograms;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::collections::BTreeMap;

/// Scan-wide relation index and worker-scoped filling.
pub trait UpfrontFillServicePort {
    /// Selected file inputs.
    type Words: FileInputsServicePort;
    /// Selected measurement policy.
    type Instruments: Instruments;
    /// Access the file policy shared with screening and evaluation.
    fn words(&self) -> &Self::Words;
    /// Compute the membership masks once during sharing.
    fn build(
        &self,
        catalog: &CatalogSnapshot,
        walk: &LanguageWalkSnapshot,
        bound: &BoundPrograms,
        binding_count: Count,
    ) -> UpfrontRelationIndex;
    /// Collect relations needed by the surviving bindings.
    fn collect_upfront_relations(
        &self,
        catalog: &CatalogSnapshot,
        group: &PreparedGroup,
        binding_nums: &[BindingNumber],
        verdicts: &[Verdict],
    ) -> Vec<Relation>;
    /// Borrow the worker resources needed for group synchronization.
    type Sync<'a, 's, S, R>: From<(
            &'a Self,
            &'a FrozenScan<'s>,
            &'a S,
            &'a mut BTreeMap<GroupKey, GroupWorkerState<S, R>>,
        )> + GroupSyncServicePort
    where
        Self: 'a,
        's: 'a,
        S: Tables + 'a,
        R: RunServicePort<S> + 'a;
    /// Borrow the worker resources needed for a group fill.
    type Fill<'a, 'l, 'f, S, R, P, F>: From<(
            &'a Self,
            &'a UpfrontFillContext<'a>,
            &'a [P],
            &'a mut GroupWorkerState<S, R>,
            &'a mut FileLend<'l, 'f, F>,
        )> + GroupFillServicePort
    where
        Self: 'a,
        'l: 'a,
        'f: 'l,
        S: Tables + 'a,
        R: RunServicePort<S> + 'a,
        P: ProjectTablesServicePort<Self::Instruments> + 'a,
        F: FactAccess + 'l;
}
/// Reuse eligible cached rows from a compatible peer.
pub trait GroupSyncServicePort {
    /// Synchronize this group before the next demand.
    fn sync_group_fact_cache(self, target_key: GroupKey);
}
/// Populate one stage of group evaluation.
pub trait GroupFillServicePort {
    /// Fill only the relations due at this stage.
    fn fill(self, stage: FillStage);
}

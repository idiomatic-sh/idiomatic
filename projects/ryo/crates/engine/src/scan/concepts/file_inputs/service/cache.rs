//! Track the partial and failed reads for one catalog.
use super::super::constants::UNAVAILABLE_CAPABILITY;
use super::super::interface::FileCacheServicePort;
use super::super::types::{FileFactCache, LazyFillState, RelationCoverage};
use super::FileInputsService;
use crate::scan::errors::PartialCause;
use crate::scan::types::PartialRead;
use ryo_relations::catalog::types::Relation;
use ryo_relations::row_writer::types::Missing;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;
impl<R, L, I> FileCacheServicePort for FileInputsService<R, L, I> {
    /// Records a catalog partial read for this file.
    fn record_partial<S: Tables>(
        &self,
        cache: &FileFactCache<S>,
        relation: Relation,
        partial: PartialRead,
    ) {
        let mut rels = cache.partial_relations.borrow_mut();
        if !rels.contains(&relation) {
            rels.push(relation);
        }
        cache.partials.borrow_mut().push(partial);
    }

    /// Records a hard lazy fill failure for `relation`.
    fn record_lazy_failure<S: Tables>(&self, cache: &FileFactCache<S>, relation: Relation) {
        let mut failed = cache.lazy_failed_relations.borrow_mut();
        if !failed.contains(&relation) {
            failed.push(relation);
        }
        cache.lazy_state.set(LazyFillState::Failed);
    }

    /// Records an unavailable-capability catalog partial read for `relation`.
    fn record_unavailable<S: Tables>(&self, cache: &FileFactCache<S>, relation: Relation) {
        self.record_partial(
            cache,
            relation,
            PartialRead::catalog(
                relation,
                PartialCause::from(UNAVAILABLE_CAPABILITY.to_owned()),
                Missing::Any,
            ),
        );
    }

    /// Appends every recorded partial read for `relation` into `out` (deduplicated).
    fn extend_partials_for<S: Tables>(
        &self,
        cache: &FileFactCache<S>,
        relation: Relation,
        out: &mut Vec<PartialRead>,
    ) -> Presence {
        if RelationCoverage::from((cache, relation)) != RelationCoverage::Partial {
            return Presence::Absent;
        }
        let mut added = Presence::Absent;
        for item in cache.partials.borrow().iter() {
            if item.catalog_relation() == Some(relation) && !out.contains(item) {
                out.push(item.clone());
                added = Presence::Present;
            }
        }
        added
    }
}

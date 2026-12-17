//! Track the partial and failed reads for one catalog.
use super::super::constants::UNAVAILABLE_CAPABILITY;
use crate::demand::interface::DemandServicePort;

use super::super::interface::FileCacheServicePort;
use super::super::types::LentProvider;
use super::super::types::{CatalogFillRequest, FillTiming, RelationSlot};
use super::super::types::{FileFactCache, LazyFillState, RelationCoverage};
use super::FileInputsService;
use std::cell::OnceCell;

use crate::scan::concepts::catalog_snapshot::types::{CapturedName, CatalogView};
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort;
use crate::scan::concepts::file_relations::types::CatalogFillMeta;
use crate::scan::errors::FileRefusal;
use crate::scan::errors::PartialCause;
use crate::scan::types::PartialRead;
use instrumentation::Instruments;

use ryo_language::connection::types::{FactAnswer, FillExtent};
use ryo_operators::operator_catalog::errors::OperatorFault;

use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::RelationName;
use ryo_relations::row_writer::types::Missing;
use ryo_relations::terms::types::AbsenceCause;

use ryo_tree::tree_lookup::interface::TreeLookupServicePort;

use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;

impl<R, L, D, I> FileCacheServicePort for FileInputsService<R, L, D, I> {
    /// Records a catalog partial read for this file.
    fn record_partial<S>(&self, cache: &FileFactCache<S>, relation: Relation, partial: PartialRead)
    where
        S: Tables,
    {
        let mut rels = cache.partial_relations.borrow_mut();
        if !rels.contains(&relation) {
            rels.push(relation);
        }
        cache.partials.borrow_mut().push(partial);
    }

    /// Records a hard lazy fill failure for `relation`.
    fn record_lazy_failure<S>(&self, cache: &FileFactCache<S>, relation: Relation)
    where
        S: Tables,
    {
        let mut failed = cache.lazy_failed_relations.borrow_mut();
        if !failed.contains(&relation) {
            failed.push(relation);
        }
        cache.lazy_state.set(LazyFillState::Failed);
    }

    /// Records an unavailable-capability catalog partial read for `relation`.
    fn record_unavailable<S>(&self, cache: &FileFactCache<S>, relation: Relation)
    where
        S: Tables,
    {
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
    fn extend_partials_for<S>(
        &self,
        cache: &FileFactCache<S>,
        relation: Relation,
        out: &mut Vec<PartialRead>,
    ) -> Presence
    where
        S: Tables,
    {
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
impl<R: FileRelationsServicePort, L: TreeLookupServicePort, D: DemandServicePort, I: Instruments>
    FileInputsService<R, L, D, I>
{
    /// Account for missing or partial rows before the buffer is committed.
    pub(super) fn record_answer<S>(
        &self,
        req: &CatalogFillRequest<'_, S>,
        answer: FactAnswer,
    ) -> Presence
    where
        S: Tables,
    {
        match answer {
            FactAnswer::Refused(cause) => {
                if cause == AbsenceCause::NotYetRead {
                    self.record_unavailable(req.facts, req.relation);
                }
                return Presence::Absent;
            }
            FactAnswer::Partial(rows) => self.record_partial(
                req.facts,
                req.relation,
                PartialRead::catalog(
                    req.relation,
                    PartialCause::from(rows.cause.as_ref().to_owned()),
                    rows.missing,
                ),
            ),
            FactAnswer::Answered(FillExtent::Whole | FillExtent::Asked) => {}
        }
        Presence::Present
    }
    /// Cache the exact refusal for future requests and track lazy failures.
    pub(super) fn finish<S>(
        &self,
        req: &CatalogFillRequest<'_, S>,
        cell: &OnceCell<RelationSlot<S::Table>>,
        answer: Result<S::Table, FileRefusal>,
    ) -> Result<(), FileRefusal>
    where
        S: Tables,
    {
        match answer {
            Ok(table) => {
                let _set = cell.set(RelationSlot::Table(table));
                Ok(())
            }
            Err(refusal) => {
                if req.timing == FillTiming::Lazy {
                    self.record_lazy_failure(req.facts, req.relation);
                }
                let _set = cell.set(RelationSlot::Refused(refusal.clone()));
                Err(refusal)
            }
        }
    }
}
impl<S: Tables> CatalogFillRequest<'_, S> {
    /// A filled slot needs no more work. Preserve a refusal across requests.
    pub(super) fn vacant(&self) -> Result<Option<&OnceCell<RelationSlot<S::Table>>>, FileRefusal> {
        let ordinal = CatalogView::from((self.catalog, self.relation)).number;
        let Some(slot) = self.facts.slots.get(usize::from(ordinal)) else {
            return Err(FileRefusal::Operator(OperatorFault::MissingInput));
        };
        match slot.get() {
            Some(RelationSlot::Table(_) | RelationSlot::Absent(_)) => Ok(None),
            Some(RelationSlot::Refused(err)) => Err(err.clone()),
            None => Ok(Some(slot)),
        }
    }
    /// Report the declared name on a rejected table.
    pub(super) fn name(&self) -> RelationName {
        CapturedName::from((self.catalog, self.relation))
            .0
            .unwrap_or_else(|| RelationName::from(String::new()))
    }
}
impl<F> LentProvider<'_, '_, F> {
    /// Bind extent and reserved-word metadata to the relation under validation.
    pub(super) fn bounds_for(&self, relation: Relation) -> CatalogFillMeta<'_> {
        CatalogFillMeta {
            language: self.language,
            relation,
            bounds: self.bounds,
            reserved: self.reserved,
        }
    }
}

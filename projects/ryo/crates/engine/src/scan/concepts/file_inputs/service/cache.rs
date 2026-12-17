//! Track the partial and failed reads for one catalog.
use super::super::constants::UNAVAILABLE_CAPABILITY;
use crate::demand::interface::DemandServicePort;

use super::super::interface::FileCacheServicePort;
use super::super::types::{CatalogFillRequest, FillTiming, RelationSlot};
use super::super::types::{FileFactCache, LazyFillState, RelationCoverage};
use super::FileFillWriter;
use super::FileInputsService;

use crate::scan::concepts::catalog_snapshot::types::{CapturedName, CatalogView};
use crate::scan::concepts::file_relations::interface::{
    FileRelationsServicePort, RelationWriteServicePort as _,
};
use crate::scan::concepts::file_relations::types::{CatalogFillMeta, FillWordState};
use crate::scan::errors::FileRefusal;
use crate::scan::errors::PartialCause;
use crate::scan::types::PartialRead;
use instrumentation::Instruments;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as _, FileFactsServicePort as FactAccess,
};
use ryo_language::connection::types::{FactAnswer, FillExtent};
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::RelationName;
use ryo_relations::row_writer::types::Missing;
use ryo_relations::terms::types::AbsenceCause;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowCount;
use ryo_table::table_write::interface::TableWriteServicePort as _;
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
    /// Performs one whole synchronous fill of `req.relation` into `req.facts`, validating extents and
    /// binding symbol words on the first nonempty `Symbol` column.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal`] when filling or extent validation fails.
    pub(super) fn populate<S, W, F>(
        &self,
        session: &mut FileFillWriter<'_, '_, Self, W, F>,
        req: &CatalogFillRequest<'_, S>,
        run_words: &mut Dictionary,
    ) -> Result<(), FileRefusal>
    where
        S: Tables,
        W: WorkerWriteServicePort<Store = S>,
        F: FactAccess,
    {
        let ordinal = CatalogView::from((req.catalog, req.relation)).number;
        let Some(slot_cell) = req.facts.slots.get(usize::from(ordinal)) else {
            return Err(FileRefusal::Operator(OperatorFault::MissingInput));
        };
        if let Some(existing) = slot_cell.get() {
            return match existing {
                RelationSlot::Table(_) | RelationSlot::Absent(_) => Ok(()),
                RelationSlot::Refused(err) => Err(err.clone()),
            };
        }
        let empty_shape = Shape::from(Vec::new());
        let shape = CatalogView::from((req.catalog, req.relation))
            .shape
            .unwrap_or(&empty_shape);
        let buffers = &mut *session.buffers;
        let prepared = buffers.prepare(shape);
        let mut filler = buffers.write_filled(&prepared);
        let safe = self
            .demands
            .safe_whole_demand(req.catalog, req.relation, req.demand);
        let answer = F::Fill::from((&mut **session.provider.facts.borrow_mut(), &mut filler)).fill(
            req.relation,
            &safe,
            &mut session.provider.file_words.borrow_mut(),
        );
        let rel_name = CapturedName::from((req.catalog, req.relation))
            .0
            .unwrap_or_else(|| RelationName::from(String::new()));
        match answer {
            FactAnswer::Refused(cause) => {
                if cause == AbsenceCause::NotYetRead {
                    self.record_unavailable(req.facts, req.relation);
                }
                drop(filler);
                let empty = buffers.write(&prepared, RowCount::from(0_usize)).finish();
                let _set = slot_cell.set(RelationSlot::Absent(empty));
                return Ok(());
            }
            FactAnswer::Partial(partial_rows) => {
                self.record_partial(
                    req.facts,
                    req.relation,
                    PartialRead::catalog(
                        req.relation,
                        PartialCause::from(partial_rows.cause.as_ref().to_owned()),
                        partial_rows.missing,
                    ),
                );
            }
            FactAnswer::Answered(FillExtent::Whole | FillExtent::Asked) => {}
        }
        let fail = |refusal: FileRefusal| -> Result<(), FileRefusal> {
            if req.timing == FillTiming::Lazy {
                self.record_lazy_failure(req.facts, req.relation);
            }
            let _set = slot_cell.set(RelationSlot::Refused(refusal.clone()));
            Err(refusal)
        };
        let validated = match FillWriterServicePort::filled(filler) {
            Ok(slot) => slot,
            Err(error) => {
                return fail(FileRefusal::Fill {
                    relation: rel_name,
                    error,
                });
            }
        };
        let file_words = session.provider.file_words.borrow();
        let mut word_cache = session.provider.word_cache.borrow_mut();
        let meta = CatalogFillMeta {
            language: session.provider.language,
            relation: req.relation,
            bounds: session.provider.bounds,
            reserved: session.provider.reserved,
        };
        let mut word_state = FillWordState {
            file_dict: &file_words,
            run_dict: run_words,
            word_cache: &mut word_cache,
        };
        match R::Write::from((&self.relations, &mut *session.buffers))
            .validate_and_bind_catalog_fill(req.catalog, &meta, &validated, &mut word_state)
        {
            Ok(table) => {
                let _set = slot_cell.set(RelationSlot::Table(table));
                Ok(())
            }
            Err(refusal) => fail(refusal),
        }
    }
}

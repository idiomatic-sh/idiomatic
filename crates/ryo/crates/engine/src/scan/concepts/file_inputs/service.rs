//! Whole catalog relation filling (`fill_catalog_relation`) and `ScreenFile` implementation over
//! `FileInputs`.

use super::types::{
    FileFactCache, FileInputs, FillTiming, LentProvider, RelationCoverage, RelationSlot,
    RunWordsView,
};
use crate::scan::concepts::file_relations::schema::{
    catalog_shape, validate_and_bind_catalog_fill,
};
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::errors::{FileRefusal, PartialCause};
use crate::screen::interface::ScreenFile;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, RowsKnown, ScreenWord,
    WordMatch, WordScan,
};
use ryo_language::{
    ByteSlice, FactAnswer, FactSource, FillCompleteness, FillExtent, SourcePath,
    UNAVAILABLE_CAPABILITY,
};
use ryo_operators::{Demand, FieldWords, FileBuffers, FrontierPlace, OperatorFault};
use ryo_plan::BindingNumber;
use ryo_relations::{AbsenceCause, Catalog, FactForm, Missing, Relation};
use ryo_symbols::{Dictionary, Lookup as _, TextBytes, TextId, TextLookup};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead as _, Count, RowCount, RowNumber, StoredRead as _,
    TableColumns as _, TableWrite as _, Tables,
};
use ryo_tree::FileTree;

/// Validates a completed catalog filler, binds its words, and stores the table or refusal in `slot_cell`.
#[expect(
    clippy::too_many_arguments,
    reason = "Slot validation bridges catalog metadata, lent provider, cache, buffers, run words, and fill timing."
)]
fn validate_and_store_slot<S, F, Cat>(
    catalog: &Cat,
    relation: Relation,
    rel_name: ryo_relations::RelationName,
    filler: S::Filler,
    provider: &LentProvider<'_, '_, F>,
    cache: &FileFactCache<S>,
    slot_cell: &std::cell::OnceCell<RelationSlot<S::Table>>,
    buffers: &mut FileBuffers<S>,
    run_words: &mut Dictionary,
    timing: FillTiming,
) -> Result<(), FileRefusal>
where
    S: Tables,
    F: FactSource + ?Sized,
    Cat: Catalog,
{
    let validated = match ryo_operators::run::service::filled(buffers, filler) {
        Ok(slot) => slot,
        Err(table_err) => {
            if timing == FillTiming::Lazy {
                cache.record_lazy_failure(relation);
            }
            let refusal = FileRefusal::Fill {
                relation: rel_name,
                error: table_err,
            };
            let _set = slot_cell.set(RelationSlot::Refused(refusal.clone()));
            return Err(refusal);
        }
    };
    let file_words = provider.file_words.borrow();
    let mut word_cache = provider.word_cache.borrow_mut();
    match validate_and_bind_catalog_fill(
        catalog,
        provider.language,
        relation,
        &validated,
        provider.bounds,
        &file_words,
        run_words,
        provider.reserved,
        &mut word_cache,
        buffers,
    ) {
        Ok(table) => {
            let _set = slot_cell.set(RelationSlot::Table(table));
            Ok(())
        }
        Err(refusal) => {
            if timing == FillTiming::Lazy {
                cache.record_lazy_failure(relation);
            }
            let _set = slot_cell.set(RelationSlot::Refused(refusal.clone()));
            Err(refusal)
        }
    }
}

/// Performs one whole synchronous fill of `relation` into `cache`, validating extents and binding
/// symbol words on the first nonempty `Symbol` column.
///
/// # Errors
///
/// Returns [`FileRefusal`] when filling or extent validation fails.
#[expect(
    clippy::too_many_arguments,
    reason = "Catalog fill coordinates catalog metadata, demand, lent provider, cache, buffers, and run words."
)]
pub(crate) fn fill_catalog_relation<S, F, Cat>(
    catalog: &Cat,
    relation: Relation,
    demand: &Demand,
    provider: &LentProvider<'_, '_, F>,
    cache: &FileFactCache<S>,
    buffers: &mut FileBuffers<S>,
    run_words: &mut Dictionary,
    timing: FillTiming,
) -> Result<(), FileRefusal>
where
    S: Tables,
    F: FactSource + ?Sized,
    Cat: Catalog,
{
    let ordinal = Count::from(usize::from(catalog.number_of(relation)));
    let Some(slot_cell) = cache.slot(ordinal) else {
        return Err(FileRefusal::Operator(OperatorFault::MissingInput));
    };
    if let Some(existing) = slot_cell.get() {
        return match existing {
            RelationSlot::Table(_) | RelationSlot::Absent(_) => Ok(()),
            RelationSlot::Refused(err) => Err(err.clone()),
        };
    }
    let shape = catalog_shape(catalog, relation);
    let prepared = ryo_operators::run::service::prepare(buffers, &shape);
    let mut filler = ryo_operators::run::service::write_filled(buffers, &prepared);
    let answer = {
        let mut facts = provider.facts.borrow_mut();
        let mut file_words = provider.file_words.borrow_mut();
        facts.fill(relation, demand, &mut file_words, &mut filler)
    };
    let rel_name =
        ryo_relations::RelationName::from(<&str>::from(catalog.name(relation)).to_owned());
    match answer {
        FactAnswer::Refused(AbsenceCause::NotYetRead) => {
            cache.record_partial(
                relation,
                PartialRead::catalog(
                    relation,
                    PartialCause::from(<&str>::from(UNAVAILABLE_CAPABILITY).to_owned()),
                    Missing::Any,
                ),
            );
            drop(filler);
            let empty =
                ryo_operators::run::service::write(buffers, &prepared, RowCount::from(0_usize))
                    .finish();
            let _set = slot_cell.set(RelationSlot::Absent(empty));
            Ok(())
        }
        FactAnswer::Refused(_) => {
            drop(filler);
            let empty =
                ryo_operators::run::service::write(buffers, &prepared, RowCount::from(0_usize))
                    .finish();
            let _set = slot_cell.set(RelationSlot::Absent(empty));
            Ok(())
        }
        FactAnswer::Partial(partial_rows) => {
            cache.record_partial(
                relation,
                PartialRead::catalog(
                    relation,
                    PartialCause::from(partial_rows.cause.as_ref().to_owned()),
                    partial_rows.missing,
                ),
            );
            validate_and_store_slot(
                catalog, relation, rel_name, filler, provider, cache, slot_cell, buffers,
                run_words, timing,
            )
        }
        FactAnswer::Answered(FillExtent::Whole | FillExtent::Asked) => validate_and_store_slot(
            catalog, relation, rel_name, filler, provider, cache, slot_cell, buffers, run_words,
            timing,
        ),
    }
}

impl<S, F, Cat> ScreenFile for FileInputs<'_, '_, S, F, Cat>
where
    S: Tables,
    F: FactSource + ?Sized,
    Cat: Catalog,
{
    type Tree = FileTree;
    type Reader<'a>
        = S::Reader<'a>
    where
        Self: 'a;

    fn path(&self) -> SourcePath<'_> {
        self.path
    }

    fn source(&self) -> ByteSlice<'_> {
        ByteSlice::from(<&[u8]>::from(self.source))
    }

    fn tree(&self) -> &FileTree {
        self.tree
    }

    fn parse(&self) -> ParseRecovery {
        self.parse
    }

    fn complete(&self) -> Completeness {
        self.completeness
    }

    fn words(&self) -> PositionWords<'_> {
        match self.position_words {
            Some(words) => PositionWords::Projected(words),
            None => PositionWords::NotProjected,
        }
    }

    fn read_in_part(&self) -> &[Relation] {
        self.partial_snapshot
    }

    fn rows_known(&self, relation: Relation) -> RowsKnown {
        if self.cache.coverage(relation) == RelationCoverage::Partial {
            return RowsKnown::Unknown;
        }
        let ordinal = Count::from(usize::from(self.catalog.number_of(relation)));
        let Some(slot) = self.cache.slot(ordinal) else {
            return RowsKnown::Unknown;
        };
        match slot.get() {
            Some(RelationSlot::Table(table)) => {
                let reader = self.reader_store.read(table);
                if usize::from(reader.rows()) == 0_usize {
                    RowsKnown::NoRows
                } else {
                    RowsKnown::Rows
                }
            }
            Some(RelationSlot::Absent(_)) => RowsKnown::NoRows,
            Some(RelationSlot::Refused(_)) => RowsKnown::Unknown,
            None => {
                let _can_lazy = self.cache.fill_completeness() == FillCompleteness::Complete
                    && !matches!(self.catalog.fact_form(relation), FactForm::NodeTable(_));
                RowsKnown::Unknown
            }
        }
    }

    fn facts(&self, relation: Relation) -> Facts<Self::Reader<'_>> {
        if self.cache.coverage(relation) == RelationCoverage::Partial {
            return Facts::Unknown;
        }
        let ordinal = Count::from(usize::from(self.catalog.number_of(relation)));
        let Some(slot) = self.cache.slot(ordinal) else {
            return Facts::Unknown;
        };
        if slot.get().is_none()
            && self.cache.fill_completeness() == FillCompleteness::Complete
            && let (Some(provider), Some(buffers_cell), RunWordsView::Lazy(words_cell)) = (
                self.provider.as_ref(),
                self.lazy_buffers,
                &self.run_words_view,
            )
        {
            let mut buffers = buffers_cell.borrow_mut();
            let mut run_words = words_cell.borrow_mut();
            let _res = fill_catalog_relation(
                self.catalog,
                relation,
                &Demand::Exists,
                provider,
                self.cache,
                &mut buffers,
                &mut run_words,
                FillTiming::Lazy,
            );
        }
        if self.cache.coverage(relation) == RelationCoverage::Partial {
            return Facts::Unknown;
        }
        match slot.get() {
            Some(RelationSlot::Table(table) | RelationSlot::Absent(table)) => {
                Facts::Rows(self.reader_store.read(table))
            }
            Some(RelationSlot::Refused(_)) | None => Facts::Unknown,
        }
    }

    #[expect(
        clippy::renamed_function_params,
        reason = "Avoids naming a production identifier `test` per fixtures-only-in-tests."
    )]
    fn any_word(
        &self,
        relation: Relation,
        column: ColumnNumber,
        mut predicate: impl FnMut(ScreenWord<'_>) -> WordMatch,
    ) -> WordScan {
        if self.cache.coverage(relation) == RelationCoverage::Partial {
            return WordScan::Unknown;
        }
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        if self.catalog.kinds(relation).get(col_idx) != Some(&CellKind::Symbol) {
            return WordScan::Unknown;
        }
        let ordinal = Count::from(usize::from(self.catalog.number_of(relation)));
        let Some(slot) = self.cache.slot(ordinal) else {
            return WordScan::Unknown;
        };
        match slot.get() {
            Some(RelationSlot::Table(table)) => {
                let reader = self.reader_store.read(table);
                let row_count = usize::from(reader.rows());
                let cursor = reader.column(column);
                for row_idx in 0_usize..row_count {
                    let raw = u64::from(
                        cursor.at(RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX))),
                    );
                    if let Ok(word_id) = u32::try_from(raw)
                        && predicate(ScreenWord::Known(TextId::from(word_id))) == WordMatch::Matches
                    {
                        return WordScan::Matched;
                    }
                }
                WordScan::NoneMatched
            }
            Some(RelationSlot::Absent(_)) => WordScan::NoneMatched,
            Some(RelationSlot::Refused(_)) | None => WordScan::Unknown,
        }
    }

    #[expect(
        clippy::renamed_function_params,
        reason = "Avoids naming a production identifier `test` per fixtures-only-in-tests."
    )]
    fn test_text(
        &self,
        word: TextId,
        predicate: impl for<'w> FnOnce(TextBytes<'w>) -> WordMatch,
    ) -> WordMatch {
        match &self.run_words_view {
            RunWordsView::Borrowed(dict) => predicate(dict.text(word)),
            RunWordsView::Lazy(cell) => predicate(cell.borrow().text(word)),
        }
    }

    fn field_words(&self) -> &[CellWord] {
        match self.field_words {
            FieldWords::Fixed(words) | FieldWords::File(words) => words,
        }
    }

    fn find(&self, spelling: TextBytes<'_>) -> TextLookup {
        match &self.run_words_view {
            RunWordsView::Borrowed(dict) => dict.find(spelling),
            RunWordsView::Lazy(cell) => cell.borrow().find(spelling),
        }
    }

    fn projection_domain(&self, _binding: BindingNumber, _place: FrontierPlace) -> DomainDemand {
        DomainDemand::Unneeded
    }
}

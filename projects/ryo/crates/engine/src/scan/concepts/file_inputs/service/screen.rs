//! Read file data for the screen phase.
use super::super::types::FileInputs;
use super::super::types::RelationSlot;
use super::super::types::RunWordsView;
use crate::scan::concepts::catalog_snapshot::types::CatalogView;
use crate::screen::types::DomainDemand;
use crate::screen::types::Facts;
use crate::screen::types::RowsKnown;
use crate::screen::types::ScreenText;
use crate::screen::types::ScreenWord;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::partition::types::CrossingBound;
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::types::BoundCutView;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::lookup::types::TextId;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::DirectSlice;
use ryo_table::table::types::RowNumber;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::borrow::Cow;
use std::cell::OnceCell;
use std::cell::Ref;
impl<S: Tables, F, W> FileInputs<'_, '_, S, F, W> {
    pub(super) fn rows_known(&self, relation: Relation) -> RowsKnown {
        match self.complete_slot(relation).and_then(OnceCell::get) {
            Some(RelationSlot::Table(table)) => {
                if usize::from(self.reader_store.read(table).rows()) == 0_usize {
                    RowsKnown::NoRows
                } else {
                    RowsKnown::Rows
                }
            }
            Some(RelationSlot::Absent(_)) => RowsKnown::NoRows,
            Some(RelationSlot::Refused(_)) | None => RowsKnown::Unknown,
        }
    }
    pub(super) fn word_column(
        &self,
        relation: Relation,
        column: ColumnNumber,
    ) -> Facts<impl Iterator<Item = ScreenWord<'_>>> {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        if CatalogView::from((self.catalog, relation))
            .kinds
            .get(col_idx)
            != Some(&CellKind::Symbol)
        {
            return Facts::Unknown;
        }
        let reader = match self.complete_slot(relation).and_then(OnceCell::get) {
            Some(RelationSlot::Table(table)) => Some(self.reader_store.read(table)),
            Some(RelationSlot::Absent(_)) => None,
            Some(RelationSlot::Refused(_)) | None => return Facts::Unknown,
        };
        Facts::Rows(reader.into_iter().flat_map(move |rows| {
            (0_usize..usize::from(rows.rows())).map(move |idx| {
                let cursor = rows.column(column);
                let cell = match cursor.direct_slice() {
                    DirectSlice::Contiguous(slice) => {
                        let Some(&cell) = slice.get(idx) else {
                            return ScreenWord::Unknown;
                        };
                        cell
                    }
                    DirectSlice::Translated => {
                        let Ok(index) = u32::try_from(idx) else {
                            return ScreenWord::Unknown;
                        };
                        cursor.at(RowNumber::from(index))
                    }
                };
                let Ok(id) = u32::try_from(u64::from(cell)) else {
                    return ScreenWord::Unknown;
                };
                ScreenWord::Known(TextId::from(id))
            })
        }))
    }
    pub(super) fn word_text(&self, word: TextId) -> ScreenText<'_> {
        match &self.run_words_view {
            RunWordsView::Borrowed(dict) => ScreenText::Direct(&dict[word]),
            RunWordsView::Frozen(dict) => ScreenText::Direct(&dict[word]),
            RunWordsView::Lazy(cell) => {
                ScreenText::Lent(Ref::map(cell.borrow(), |dict| &dict[word]))
            }
        }
    }
    pub(super) fn projection_domain(
        &self,
        binding: BindingNumber,
        place: FrontierPlace,
    ) -> DomainDemand {
        if let Ok(RuleCut::Split(cut)) = BoundCutView::from((self.bound, binding)).0
            && let Some(crossing) = cut.crossing.get(usize::from(place.input))
            && matches!(
                crossing.bound,
                CrossingBound::KeyedBy { .. }
                    | CrossingBound::Reachable(_)
                    | CrossingBound::BelowAncestorDomain(_)
            )
        {
            DomainDemand::Needed
        } else {
            DomainDemand::Unneeded
        }
    }
    pub(super) fn read_in_part(&self) -> Cow<'_, [Relation]> {
        let partials = self.cache.partial_relations.borrow();
        if partials.is_empty() {
            Cow::Borrowed(&[])
        } else {
            Cow::Owned(partials.clone())
        }
    }
}

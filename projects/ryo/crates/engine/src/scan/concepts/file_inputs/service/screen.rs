//! Screening reader slot checks, column word decoding, and projection domain helpers.
use super::super::types::{FactCacheLog, RelationCoverage, RelationSlot};
use crate::scan::concepts::catalog_snapshot::types::CatalogView;
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::screen::types::{DomainDemand, ScreenWord};
use ryo_operators::prepare::types::FrontierPlace;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::partition::types::{CrossingBound, RuleCut};
use ryo_programs::bind::types::{BoundCutView, BoundPrograms};
use ryo_relations::catalog::types::Relation;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord};
use ryo_tree::tree_read::types::Presence;
use std::borrow::Cow;
use std::cell::OnceCell;

/// Copies recorded partial relations out of `log`, borrowing an empty slice when clean.
pub(super) fn read_in_part(log: &FactCacheLog) -> Cow<'static, [Relation]> {
    if log.partial_relations.is_empty() {
        Cow::Borrowed(&[])
    } else {
        Cow::Owned(log.partial_relations.clone())
    }
}

/// Checks whether `(relation, column)` has `CellKind::Symbol` in `catalog`.
pub(super) fn is_symbol_column(
    catalog: &CatalogSnapshot,
    relation: Relation,
    column: ColumnNumber,
) -> Presence {
    let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    if CatalogView::from((catalog, relation)).kinds.get(col_idx) == Some(&CellKind::Symbol) {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Decodes one `CellWord` into a `ScreenWord`, returning `Unknown` for out-of-range ordinals.
pub(super) fn decode_screen_word(cell: CellWord) -> ScreenWord<'static> {
    let Ok(id) = u32::try_from(u64::from(cell)) else {
        return ScreenWord::Unknown;
    };
    ScreenWord::Known(TextId::from(id))
}

/// Checks slot vacancy for lazy screening fill, preserving prior refusals.
pub(super) fn vacant_slot<'a, T>(
    slots: &'a [OnceCell<RelationSlot<T>>],
    catalog: &CatalogSnapshot,
    relation: Relation,
) -> Option<&'a OnceCell<RelationSlot<T>>> {
    let ordinal = CatalogView::from((catalog, relation)).number;
    let slot = slots.get(usize::from(ordinal))?;
    match slot.get() {
        Some(RelationSlot::Table(_) | RelationSlot::Absent(_) | RelationSlot::Refused(_)) => None,
        None => Some(slot),
    }
}

/// Borrows the slot for `relation` when it is not recorded as partial in `log`.
pub(super) fn complete_slot<'b, T>(
    slots: &'b [OnceCell<RelationSlot<T>>],
    catalog: &CatalogSnapshot,
    log: &FactCacheLog,
    relation: Relation,
) -> Option<&'b OnceCell<RelationSlot<T>>> {
    if log.coverage_of(relation) == RelationCoverage::Partial {
        return None;
    }
    slots.get(usize::from(CatalogView::from((catalog, relation)).number))
}

/// Restricts projection to the domain proved by `binding`.
pub(super) fn projection_domain_for(
    bound: &BoundPrograms,
    binding: BindingNumber,
    place: FrontierPlace,
) -> DomainDemand {
    if let Ok(RuleCut::Split(cut)) = BoundCutView::from((bound, binding)).0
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

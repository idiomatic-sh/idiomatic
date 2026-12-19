//! Fact cache log management, partial read tracking, and slot fill helpers.
use super::super::constants::UNAVAILABLE_CAPABILITY;
use super::super::types::{
    CatalogFillRequest, FactCacheLog, FillTiming, LazyFillState, RefusalSlot, RelationCoverage,
    RelationSlot, WordSlice,
};
use crate::scan::concepts::catalog_snapshot::types::{CapturedName, CapturedShape, CatalogView};
use crate::scan::concepts::file_relations::types::{
    CatalogFillMeta, CatalogSnapshot, ExtentBounds,
};
use crate::scan::errors::{FileRefusal, PartialCause};
use crate::scan::types::{FileLanguage, LanguageWalkSnapshot, PartialRead, PartialRelation};
use ryo_language::connection::types::{FactAnswer, FillExtent};
use ryo_operators::operator_catalog::errors::{FillMessage, OperatorFault};
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::{LanguageName, RelationName};
use ryo_relations::row_writer::types::Missing;
use ryo_relations::terms::types::AbsenceCause;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, Count, ReservedWords};
use ryo_tree::tree_read::types::Presence;
use std::borrow::Cow;
use std::cell::OnceCell;

/// Resolves the static table `Shape` for `relation` in `catalog`, falling back to `fallback`.
pub(super) fn relation_shape<'a>(
    catalog: &'a CatalogSnapshot,
    relation: Relation,
    fallback: &'a Shape,
) -> &'a Shape {
    CapturedShape::from((catalog, relation))
        .0
        .unwrap_or(fallback)
}

/// Records an unavailable-capability partial when `language` is claimed and `relation` is not absent.
pub(super) fn record_unavailable_if_claimed(
    log: &mut FactCacheLog,
    language: FileLanguage,
    walk: &LanguageWalkSnapshot,
    relation: Relation,
) {
    if language != FileLanguage::Unclaimed && !walk.absent_coverage.contains(&relation) {
        log.record_unavailable(relation);
    }
}

/// Builds `CatalogFillMeta` for one catalog relation fill.
pub(super) fn catalog_fill_meta<'a>(
    language: &'a LanguageName,
    relation: Relation,
    bounds: ExtentBounds,
    reserved: &'a ReservedWords,
) -> CatalogFillMeta<'a> {
    CatalogFillMeta {
        language,
        relation,
        bounds,
        reserved,
    }
}

/// Collects interned `TextId` words into an owned `WordSlice`.
pub(super) fn word_slice_from_iter(iter: impl IntoIterator<Item = TextId>) -> WordSlice {
    WordSlice(Cow::Owned(
        iter.into_iter()
            .map(|id| CellWord::from(u64::from(u32::from(id))))
            .collect(),
    ))
}

/// Extracts an owned table from a populated or absent `OnceCell` slot.
pub(super) fn slot_into_table<T>(slot: OnceCell<RelationSlot<T>>) -> Option<T> {
    match slot.into_inner() {
        Some(RelationSlot::Table(table) | RelationSlot::Absent(table)) => Some(table),
        Some(RelationSlot::Refused(_)) | None => None,
    }
}

/// Allocates `relation_count` vacant write-once relation slots.
pub(super) fn vacant_slots<T>(relation_count: Count) -> Vec<OnceCell<RelationSlot<T>>> {
    core::iter::repeat_with(OnceCell::new)
        .take(usize::from(relation_count))
        .collect()
}

/// Appends `relation` to `vec` only if it is not already recorded.
pub(super) fn push_unique_relation(vec: &mut Vec<Relation>, relation: Relation) {
    if !vec.contains(&relation) {
        vec.push(relation);
    }
}

/// Stashes the first typed [`FileRefusal`] in `out` and wraps its text as `OperatorFault::Fill`.
pub(super) fn record_refusal(out: RefusalSlot<'_>, refusal: &FileRefusal) -> OperatorFault {
    if let RefusalSlot::Capture(slot) = out {
        let _set = slot.set(refusal.clone());
    }
    OperatorFault::Fill(FillMessage::from(refusal.to_string()))
}

/// Checks slot vacancy for `req`, preserving any prior refusal across requests.
pub(super) fn catalog_slot<'a, T>(
    slots: &'a [OnceCell<RelationSlot<T>>],
    req: &CatalogFillRequest<'_>,
) -> Result<Option<&'a OnceCell<RelationSlot<T>>>, FileRefusal> {
    let ordinal = CatalogView::from((req.catalog, req.relation)).number;
    let Some(slot) = slots.get(usize::from(ordinal)) else {
        return Err(FileRefusal::Operator(OperatorFault::MissingInput));
    };
    match slot.get() {
        Some(RelationSlot::Table(_) | RelationSlot::Absent(_)) => Ok(None),
        Some(RelationSlot::Refused(err)) => Err(err.clone()),
        None => Ok(Some(slot)),
    }
}

/// Returns the declared relation name for diagnostics on a rejected fill.
pub(super) fn catalog_name(req: &CatalogFillRequest<'_>) -> RelationName {
    CapturedName::from((req.catalog, req.relation))
        .0
        .unwrap_or_else(|| RelationName::from(String::new()))
}

/// Records missing or partial provider rows for `relation` into `log`.
pub(super) fn record_fill_answer(
    log: &mut FactCacheLog,
    relation: Relation,
    answer: FactAnswer,
) -> Presence {
    match answer {
        FactAnswer::Refused(cause) => {
            if cause == AbsenceCause::NotYetRead {
                log.record_unavailable(relation);
            }
            return Presence::Absent;
        }
        FactAnswer::Partial(rows) => {
            log.record_partial(
                relation,
                PartialRead {
                    relation: relation.into(),
                    cause: PartialCause::from(rows.cause.as_ref().to_owned()),
                    lacking: rows.missing,
                },
            );
        }
        FactAnswer::Answered(FillExtent::Whole | FillExtent::Asked) => {}
    }
    Presence::Present
}

/// Caches a validated filled table or refusal and flags lazy failures.
pub(super) fn finish_fill_slot<T>(
    log: &mut FactCacheLog,
    req: &CatalogFillRequest<'_>,
    cell: &OnceCell<RelationSlot<T>>,
    answer: Result<T, FileRefusal>,
) -> Result<(), FileRefusal> {
    match answer {
        Ok(table) => {
            let _set = cell.set(RelationSlot::Table(table));
            Ok(())
        }
        Err(refusal) => {
            if req.timing == FillTiming::Lazy {
                log.record_lazy_failure(req.relation);
            }
            let _set = cell.set(RelationSlot::Refused(refusal.clone()));
            Err(refusal)
        }
    }
}

impl FactCacheLog {
    /// Records a partial read for `relation` in contiguous insertion-ordered logs.
    pub(super) fn record_partial(&mut self, relation: Relation, partial: PartialRead) {
        push_unique_relation(&mut self.partial_relations, relation);
        self.partials.push(partial);
    }

    /// Records a hard lazy fill failure for `relation`.
    pub(super) fn record_lazy_failure(&mut self, relation: Relation) {
        push_unique_relation(&mut self.lazy_failed_relations, relation);
        self.lazy_failed = LazyFillState::Failed;
    }

    /// Records an unavailable-capability partial read for `relation`.
    pub(super) fn record_unavailable(&mut self, relation: Relation) {
        self.record_partial(
            relation,
            PartialRead {
                relation: relation.into(),
                cause: PartialCause::from(UNAVAILABLE_CAPABILITY.to_owned()),
                lacking: Missing::Any,
            },
        );
    }

    /// Clears all recorded diagnostics while preserving contiguous `Vec` capacities.
    pub(super) fn clear(&mut self) {
        self.partial_relations.clear();
        self.partials.clear();
        self.lazy_failed_relations.clear();
        self.lazy_failed = LazyFillState::Clean;
    }

    /// Reports whether `relation` has been recorded as partial on this file.
    pub(super) fn coverage_of(&self, relation: Relation) -> RelationCoverage {
        if self.partial_relations.contains(&relation) {
            RelationCoverage::Partial
        } else {
            RelationCoverage::Complete
        }
    }

    /// Appends every recorded partial read for `relation` into `out` (deduplicated).
    pub(super) fn extend_partials_for(
        &self,
        relation: Relation,
        out: &mut Vec<PartialRead>,
    ) -> Presence {
        if self.coverage_of(relation) != RelationCoverage::Partial {
            return Presence::Absent;
        }
        let target_rel: PartialRelation = relation.into();
        let mut added = Presence::Absent;
        for item in &self.partials {
            if item.relation == target_rel && !out.contains(item) {
                out.push(item.clone());
                added = Presence::Present;
            }
        }
        added
    }
}

//! Plan-input slot lookup, extent classification, path/render error mapping, and domain checks.
use super::super::types::{FileInputs, FillTarget, RelationSlot};
use super::cache;
use crate::scan::concepts::catalog_snapshot::types::{CapturedExtent, CatalogView};
use crate::scan::constants::{EMPTY_BYTES, NO_NUMBERED_FILE_RENDER};
use crate::scan::errors::FileRefusal;
use core::fmt::Display;
use ryo_language::author::types::SourcePath;
use ryo_operators::file_resources::types::CapturePath;
use ryo_operators::operator_catalog::errors::{OperatorFault, RenderRefusal};
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::run::types::{FactRows, HeldRows, NativeExtent, RunPhase};
use ryo_operators::steps::types::RelationInput;
use ryo_programs::bind::types::{BoundInputView, InputSource};
use ryo_relations::catalog::types::{
    Expansions, FactForm, NodeExtent, Relation, RowScope, TreeReading,
};
use ryo_relations::cells::types::FileId;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::TableOrdinal;
use ryo_table::table::types::{CellWord, Count};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;
use std::path::Path;
use std::sync::Arc;

/// Reports the missing language model when rendering was requested.
pub(super) fn no_renderer() -> OperatorFault {
    OperatorFault::RenderRefused {
        refusal: RenderRefusal::from(NO_NUMBERED_FILE_RENDER.to_owned()),
    }
}

/// Wraps a provider render error message as `OperatorFault::RenderRefused`.
pub(super) fn render_refused(failure: impl Display) -> OperatorFault {
    OperatorFault::RenderRefused {
        refusal: RenderRefusal::from(failure.to_string()),
    }
}

/// Borrows the path spelling for a file cell.
pub(super) fn lookup_path<'a>(paths: &'a [SourcePath<'a>], file: CellWord) -> TextBytes<'a> {
    let idx = usize::try_from(u64::from(file)).unwrap_or(usize::MAX);
    match paths.get(idx) {
        Some(path) => TextBytes::from(path.as_ref().as_bytes()),
        None => TextBytes::from(EMPTY_BYTES),
    }
}

/// Resolves a captured path, rejecting out-of-range file cells.
pub(super) fn resolve_capture_path(
    paths: &[SourcePath<'_>],
    file: CellWord,
) -> Result<CapturePath, OperatorFault> {
    let idx = usize::try_from(u64::from(file)).unwrap_or(usize::MAX);
    let Some(path) = paths.get(idx) else {
        return Err(OperatorFault::UnboundCaptureFile);
    };
    let owned: Arc<Path> = Arc::from(Path::new(path.as_ref()));
    Ok(CapturePath::from(owned))
}

/// Builds a `FileId` phase marker for operator evaluation.
pub(super) fn file_phase<'a>(file: FileId) -> RunPhase<'a> {
    RunPhase::File(CellWord::from(u64::from(u32::from(file))))
}

/// Converts held input index to a withheld `HeldRows` table handle.
pub(super) fn withheld_input<T>(index: Count) -> HeldRows<T> {
    HeldRows::Withheld(TableOrdinal::from_index(usize::from(index)).0.into())
}

impl<S> FileInputs<'_, S>
where
    S: Tables,
{
    /// Selects a vacant slot when `relation` can be produced locally, recording its catalog demand.
    pub(super) fn requested_fill(
        &self,
        relation: RelationInput,
        slots: &[OnceCell<RelationSlot<S::Table>>],
        demanded: &mut Vec<Relation>,
    ) -> Result<Option<FillTarget>, OperatorFault> {
        let InputSource::Filled(rel) = BoundInputView::from((self.bound, relation)).0 else {
            return Ok(None);
        };
        cache::push_unique_relation(demanded, rel);
        let ordinal = usize::from(CatalogView::from((self.catalog, rel)).number);
        let Some(slot_cell) = slots.get(ordinal) else {
            return Err(OperatorFault::MissingInput);
        };
        if slot_cell.get().is_some() {
            return Ok(None);
        }
        if CatalogView::from((self.catalog, rel)).engine_kind.is_some()
            || CatalogView::from((self.catalog, rel)).scope == RowScope::Project
            || self.walk.project_supplied.contains(&rel)
        {
            return Err(OperatorFault::MissingInput);
        }
        Ok(Some(FillTarget {
            relation: rel,
            ordinal: Count::from(ordinal),
        }))
    }

    /// Classifies the tree extent after accounting for materialized facts.
    pub(super) fn native_extent(
        &self,
        relation: RelationInput,
        slots: &[OnceCell<RelationSlot<S::Table>>],
    ) -> NativeExtent {
        let resolve_tree_extent = |rel: Relation| match CatalogView::from((self.catalog, rel))
            .tree_reading
        {
            TreeReading::Nodes
            | TreeReading::Edges
            | TreeReading::Places
            | TreeReading::TokenLinks => match CatalogView::from((self.catalog, rel)).fact_form {
                Some(FactForm::NodeTable(_)) => {
                    let expansions = if self.walk.expansions_included.contains(&rel) {
                        Expansions::Included
                    } else {
                        Expansions::Excluded
                    };
                    match CapturedExtent::from((self.catalog, rel, expansions)).0 {
                        NodeExtent::Own => NativeExtent::Own,
                        NodeExtent::Embedded => NativeExtent::Whole,
                    }
                }
                Some(FactForm::Filled { .. }) | None => NativeExtent::Own,
            },
            TreeReading::Filled => NativeExtent::Filled,
        };
        match BoundInputView::from((self.bound, relation)).0 {
            InputSource::Absent => match self.walk.input_relations.get(&relation).copied() {
                Some(rel) => resolve_tree_extent(rel),
                None => {
                    if self.walk.expansions_included.iter().any(|&rel| {
                        matches!(
                            CatalogView::from((self.catalog, rel)).fact_form,
                            Some(FactForm::NodeTable(_))
                        ) && CapturedExtent::from((self.catalog, rel, Expansions::Included)).0
                            == NodeExtent::Embedded
                    }) {
                        NativeExtent::Whole
                    } else {
                        NativeExtent::Own
                    }
                }
            },
            InputSource::Named(_) | InputSource::Project(_) | InputSource::Hosted(_) => {
                NativeExtent::Filled
            }
            InputSource::Filled(rel) => {
                let ordinal = CatalogView::from((self.catalog, rel)).number;
                if matches!(
                    slots.get(usize::from(ordinal)).and_then(OnceCell::get),
                    Some(RelationSlot::Table(_))
                ) {
                    return NativeExtent::Filled;
                }
                resolve_tree_extent(rel)
            }
        }
    }

    /// Reads an input relation, recording any catalog demand and refusal for the calling rule.
    pub(super) fn facts(
        &self,
        relation: RelationInput,
        slots: &[OnceCell<RelationSlot<S::Table>>],
        demanded: &mut Vec<Relation>,
    ) -> FactRows<S::Table> {
        match BoundInputView::from((self.bound, relation)).0 {
            InputSource::Filled(rel) => {
                cache::push_unique_relation(demanded, rel);
                let ordinal = CatalogView::from((self.catalog, rel)).number;
                match slots.get(usize::from(ordinal)).and_then(OnceCell::get) {
                    Some(RelationSlot::Table(table) | RelationSlot::Absent(table)) => {
                        FactRows::Lent(table.clone())
                    }
                    Some(RelationSlot::Refused(err)) => {
                        FactRows::Refused(cache::record_refusal(self.refusal_out, err))
                    }
                    None => FactRows::Refused(OperatorFault::MissingInput),
                }
            }
            InputSource::Named(name) => {
                if let Some(entry) = self
                    .named_errors
                    .iter()
                    .find(|entry| entry.relation == name)
                {
                    return FactRows::Refused(cache::record_refusal(
                        self.refusal_out,
                        &entry.value,
                    ));
                }
                match self
                    .named_tables
                    .iter()
                    .find(|entry| entry.relation == name)
                {
                    Some(entry) => FactRows::Lent(entry.value.clone()),
                    None => FactRows::Refused(OperatorFault::MissingInput),
                }
            }
            InputSource::Project(name) => match self
                .project_tables
                .iter()
                .find(|entry| entry.relation == name)
            {
                Some(entry) => FactRows::Lent(entry.value.clone()),
                None => FactRows::Refused(OperatorFault::MissingInput),
            },
            InputSource::Hosted(number) => match self.hosted_entry(number) {
                Some(Ok(table)) => FactRows::Lent(table.clone()),
                Some(Err(err)) => FactRows::Refused(cache::record_refusal(self.refusal_out, err)),
                None => FactRows::Refused(OperatorFault::MissingInput),
            },
            InputSource::Absent => FactRows::Refused(OperatorFault::MissingInput),
        }
    }

    /// Resolves `number` through the active binding's declared `HostSource`s.
    pub(super) fn hosted_entry(
        &self,
        number: HostedNumber,
    ) -> Option<&Result<S::Table, FileRefusal>> {
        let source = self.binding_hosted.iter().find(|src| src.table == number)?;
        self.hosted.get(source)
    }
}

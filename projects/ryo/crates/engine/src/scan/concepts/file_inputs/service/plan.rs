//! Read file data for the plan phase.
use super::super::types::RelationCoverage;
use super::super::types::RelationSlot;
use super::super::types::{FileInputs, FileResources, FillTarget};
use crate::scan::concepts::catalog_snapshot::types::CapturedExtent;
use crate::scan::concepts::catalog_snapshot::types::CatalogView;
use crate::scan::constants::EMPTY_BYTES;
use crate::scan::errors::FileRefusal;
use ryo_operators::file_resources::types::CapturePath;
use ryo_operators::operator_catalog::errors::FillMessage;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::run::types::FactRows;
use ryo_operators::run::types::HeldRows;
use ryo_operators::run::types::NativeExtent;
use ryo_operators::steps::types::RelationInput;
use ryo_programs::bind::types::BoundInputView;
use ryo_programs::bind::types::InputSource;
use ryo_relations::catalog::types::Expansions;
use ryo_relations::catalog::types::FactForm;
use ryo_relations::catalog::types::NodeExtent;
use ryo_relations::catalog::types::TreeReading;
use ryo_relations::catalog::types::{Relation, RowScope};
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;
use std::cell::RefCell;
use std::path::Path;
use std::sync::Arc;
impl<S: Tables, F, W> FileInputs<'_, '_, S, F, W> {
    pub(super) fn requested_fill(
        &self,
        relation: RelationInput,
    ) -> Result<Option<FillTarget<'_, S::Table>>, OperatorFault> {
        let InputSource::Filled(rel) = BoundInputView::from((self.bound, relation)).0 else {
            return Ok(None);
        };
        self.record_demanded_catalog(rel);
        let slot_cell = self.fill_slot(rel)?;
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
            slot: slot_cell,
        }))
    }
    fn fill_slot(&self, rel: Relation) -> Result<&OnceCell<RelationSlot<S::Table>>, OperatorFault> {
        let ordinal = CatalogView::from((self.catalog, rel)).number;
        let Some(slot_cell) = self.cache.as_ref().get(usize::from(ordinal)) else {
            return Err(OperatorFault::MissingInput);
        };
        Ok(slot_cell)
    }
    pub(super) fn native_extent(&self, relation: RelationInput) -> NativeExtent {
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
                    self.cache
                        .as_ref()
                        .get(usize::from(ordinal))
                        .and_then(OnceCell::get),
                    Some(RelationSlot::Table(_))
                ) {
                    return NativeExtent::Filled;
                }
                resolve_tree_extent(rel)
            }
        }
    }
    pub(super) fn facts(&self, relation: RelationInput) -> FactRows<S::Table> {
        match BoundInputView::from((self.bound, relation)).0 {
            InputSource::Filled(rel) => {
                self.record_demanded_catalog(rel);
                let ordinal = CatalogView::from((self.catalog, rel)).number;
                match self
                    .cache
                    .as_ref()
                    .get(usize::from(ordinal))
                    .and_then(OnceCell::get)
                {
                    Some(RelationSlot::Table(table) | RelationSlot::Absent(table)) => {
                        FactRows::Lent(table.clone())
                    }
                    Some(RelationSlot::Refused(err)) => {
                        FactRows::Refused(record_refusal(self.refusal_out, err))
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
                    return FactRows::Refused(record_refusal(self.refusal_out, &entry.value));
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
                Some(Err(err)) => FactRows::Refused(record_refusal(self.refusal_out, err)),
                None => FactRows::Refused(OperatorFault::MissingInput),
            },
            InputSource::Absent => FactRows::Refused(OperatorFault::MissingInput),
        }
    }
    pub(super) fn hosted(&self, number: HostedNumber) -> HeldRows<S::Table> {
        match self.hosted_entry(number) {
            Some(Ok(table)) => HeldRows::Held(table.clone()),
            Some(Err(_)) | None => HeldRows::Withheld(u32::from(number).into()),
        }
    }
    pub(super) fn supplied(&self, number: InputNumber) -> HeldRows<S::Table> {
        HeldRows::Withheld(
            u32::try_from(usize::from(number))
                .unwrap_or(u32::MAX)
                .into(),
        )
    }
    /// Borrows the slot for `relation` when it is not recorded as partial.
    pub(super) fn complete_slot(
        &self,
        relation: Relation,
    ) -> Option<&OnceCell<RelationSlot<S::Table>>> {
        (RelationCoverage::from((self.cache, relation)) != RelationCoverage::Partial)
            .then(|| {
                self.cache.as_ref().get(usize::from(
                    CatalogView::from((self.catalog, relation)).number,
                ))
            })
            .flatten()
    }

    /// Resolves `number` through the active binding's declared `HostSource`s so distinct
    /// suppliers sharing a [`HostedNumber`] in the same load never collide.
    fn hosted_entry(&self, number: HostedNumber) -> Option<&Result<S::Table, FileRefusal>> {
        let source = self.binding_hosted.iter().find(|src| src.table == number)?;
        self.hosted.get(source)
    }

    /// Records that this binding demanded catalog `relation` via `PlanInputs::facts` or `fill`.
    pub(super) fn record_demanded_catalog(&self, relation: Relation) {
        let mut demanded = self.demanded_catalog.borrow_mut();
        if !demanded.contains(&relation) {
            demanded.push(relation);
        }
    }
}
/// Stashes the first typed [`FileRefusal`] in `out` and wraps its text as `OperatorFault::Fill`.
pub(super) fn record_refusal(
    out: Option<&RefCell<Option<FileRefusal>>>,
    refusal: &FileRefusal,
) -> OperatorFault {
    if let Some(slot) = out {
        let mut guard = slot.borrow_mut();
        if guard.is_none() {
            *guard = Some(refusal.clone());
        }
    }
    OperatorFault::Fill(FillMessage::from(refusal.to_string()))
}
impl<F> FileResources<'_, '_, F> {
    pub(super) fn path(&self, file: CellWord) -> TextBytes<'_> {
        let idx = usize::try_from(u64::from(file)).unwrap_or(usize::MAX);
        match self.paths.get(idx) {
            Some(path) => TextBytes::from(path.as_ref().as_bytes()),
            None => TextBytes::from(EMPTY_BYTES),
        }
    }

    pub(super) fn capture_path(&self, file: CellWord) -> Result<CapturePath, OperatorFault> {
        let idx = usize::try_from(u64::from(file)).unwrap_or(usize::MAX);
        let Some(path) = self.paths.get(idx) else {
            return Err(OperatorFault::UnboundCaptureFile);
        };
        let owned: Arc<Path> = Arc::from(Path::new(path.as_ref()));
        Ok(CapturePath::from(owned))
    }
}

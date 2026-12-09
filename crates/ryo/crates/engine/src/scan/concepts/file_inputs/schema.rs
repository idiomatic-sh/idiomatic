//! Implementations of `PlanInputs`, `RenderRows`, and `Resources` over `FileInputs` and `FileResources`.

use super::service::fill_catalog_relation;
use super::types::{FileInputs, FileResources, FillTiming, RelationSlot, StepRenderer};
use crate::scan::constants::NO_NUMBERED_FILE_RENDER;
use crate::scan::errors::FileRefusal;
use ryo_language::{FactSource, FillCompleteness};
use ryo_operators::{
    BoundObservationPlace, CapturePath, Demand, FactRows, FieldWords, FileBuffers, FillMessage,
    FrontierPlace, HeldRows, HostedNumber, InputNumber, NativeExtent, OpenFileBytes, OperatorFault,
    PlanInputs, RelationInput, RenderOutcome, RenderRefusal, RenderRequest, RenderRows, Resources,
    RunPhase, TextCarriage,
};
use ryo_programs::InputSource;
use ryo_relations::{Catalog, FactForm, NodeExtent, TreeReading};
use ryo_symbols::{Dictionary, Intern as _, Lookup as _, TextBytes, TextId};
use ryo_table::{CellWord, Count, Tables};
use ryo_tree::FileTree;
use std::path::Path;
use std::sync::Arc;

/// Empty byte slice used when a file cell falls outside `paths`.
const EMPTY_BYTES: &[u8] = &[];

/// Stashes the first typed [`FileRefusal`] in `out` and wraps its text as `OperatorFault::Fill`.
fn record_refusal(
    out: Option<&std::cell::RefCell<Option<FileRefusal>>>,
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

impl<S, F, Cat> PlanInputs<S> for FileInputs<'_, '_, S, F, Cat>
where
    S: Tables,
    F: FactSource + ?Sized,
    Cat: Catalog,
{
    type Tree = FileTree;

    fn facts(&self, relation: RelationInput) -> FactRows<S::Table> {
        match ryo_programs::input(self.bound, relation) {
            InputSource::Filled(rel) => {
                let ordinal = Count::from(usize::from(self.catalog.number_of(rel)));
                match self.cache.slot(ordinal).and_then(std::cell::OnceCell::get) {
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
                if let Some(err) = self.named_errors.get(&name) {
                    return FactRows::Refused(record_refusal(self.refusal_out, err));
                }
                match self.named_tables.get(&name) {
                    Some(table) => FactRows::Lent(table.clone()),
                    None => FactRows::Refused(OperatorFault::MissingInput),
                }
            }
            InputSource::Project(name) => match self.project_tables.get(&name) {
                Some(table) => FactRows::Lent(table.clone()),
                None => FactRows::Refused(OperatorFault::MissingInput),
            },
            InputSource::Hosted(number) => match self.hosted.get(&number) {
                Some(Ok(table)) => FactRows::Lent(table.clone()),
                Some(Err(err)) => FactRows::Refused(record_refusal(self.refusal_out, err)),
                None => FactRows::Refused(OperatorFault::MissingInput),
            },
            InputSource::Absent => FactRows::Refused(OperatorFault::MissingInput),
        }
    }

    fn fill(
        &mut self,
        relation: RelationInput,
        demand: &Demand,
        buffers: &mut FileBuffers<S>,
        symbols: &mut Dictionary,
    ) -> Result<(), OperatorFault> {
        let InputSource::Filled(rel) = ryo_programs::input(self.bound, relation) else {
            return Ok(());
        };
        let ordinal = Count::from(usize::from(self.catalog.number_of(rel)));
        if self
            .cache
            .slot(ordinal)
            .and_then(std::cell::OnceCell::get)
            .is_some()
        {
            return Ok(());
        }
        let Some(provider) = self.provider.as_ref() else {
            return Ok(());
        };
        let timing = if self.cache.fill_completeness() == FillCompleteness::Complete {
            FillTiming::Lazy
        } else {
            FillTiming::Eager
        };
        fill_catalog_relation(
            self.catalog,
            rel,
            demand,
            provider,
            self.cache,
            buffers,
            symbols,
            timing,
        )
        .map_err(|err| record_refusal(self.refusal_out, &err))
    }

    fn frontier(&self, _place: FrontierPlace) -> HeldRows<S::Table> {
        HeldRows::Withheld(0_u32.into())
    }

    fn hosted(&self, number: HostedNumber) -> HeldRows<S::Table> {
        match self.hosted.get(&number) {
            Some(Ok(table)) => HeldRows::Held(table.clone()),
            Some(Err(_)) | None => HeldRows::Withheld(u32::from(number).into()),
        }
    }

    fn supplied(&self, number: InputNumber) -> HeldRows<S::Table> {
        HeldRows::Withheld(
            u32::try_from(usize::from(number))
                .unwrap_or(u32::MAX)
                .into(),
        )
    }

    fn observation(&self, _place: BoundObservationPlace) -> HeldRows<S::Table> {
        HeldRows::Withheld(0_u32.into())
    }

    fn tree(&self) -> &Self::Tree {
        self.tree
    }

    fn phase(&self) -> RunPhase<'_> {
        RunPhase::File(CellWord::from(u64::from(u32::from(self.file))))
    }

    fn kind_words(&self) -> &[CellWord] {
        self.kind_words
    }

    fn field_words(&self) -> FieldWords<'_> {
        match self.field_words {
            FieldWords::Fixed(words) => FieldWords::Fixed(words),
            FieldWords::File(words) => FieldWords::File(words),
        }
    }

    fn native_extent(&self, relation: RelationInput) -> NativeExtent {
        let InputSource::Filled(rel) = ryo_programs::input(self.bound, relation) else {
            return NativeExtent::Filled;
        };
        let ordinal = Count::from(usize::from(self.catalog.number_of(rel)));
        if matches!(
            self.cache.slot(ordinal).and_then(std::cell::OnceCell::get),
            Some(RelationSlot::Table(_))
        ) {
            return NativeExtent::Filled;
        }
        match self.catalog.tree_reading(rel) {
            TreeReading::Nodes
            | TreeReading::Edges
            | TreeReading::Places
            | TreeReading::TokenLinks => match self.catalog.fact_form(rel) {
                FactForm::NodeTable(extent) => {
                    let expansions = match self.walk {
                        Some(engine) => engine.includes_expansions(rel),
                        None => ryo_relations::Expansions::Excluded,
                    };
                    let effective = self.catalog.effective_extent(extent, expansions);
                    match effective {
                        NodeExtent::Own => NativeExtent::Own,
                        NodeExtent::Embedded => NativeExtent::Whole,
                    }
                }
                FactForm::Filled { .. } => NativeExtent::Own,
            },
            TreeReading::Filled => NativeExtent::Filled,
        }
    }

    fn text_kinds(&self) -> &[TextCarriage] {
        self.text_kinds
    }
}

impl<F> RenderRows for StepRenderer<'_, '_, F>
where
    F: FactSource + ?Sized,
{
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
        mut each: impl FnMut(RenderOutcome) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault> {
        for request in requests {
            let (Some(facts_cell), Some(file_words_cell)) = (self.facts, self.file_words) else {
                return Err(OperatorFault::RenderRefused {
                    refusal: RenderRefusal::from(NO_NUMBERED_FILE_RENDER.to_owned()),
                });
            };
            let raw_outcome = {
                let mut facts = facts_cell.borrow_mut();
                let mut file_words = file_words_cell.borrow_mut();
                facts.render(request, &mut file_words)
            };
            let outcome = match raw_outcome {
                Ok(RenderOutcome::NotApplicable) => RenderOutcome::NotApplicable,
                Ok(RenderOutcome::Unsupported(reason)) => RenderOutcome::Unsupported(reason),
                Ok(RenderOutcome::Rendered(file_id)) => {
                    let run_id = {
                        let file_words = file_words_cell.borrow();
                        let spelling = file_words.text(file_id);
                        self.run_words.intern(spelling)
                    };
                    RenderOutcome::Rendered(run_id)
                }
                Err(walk_err) => {
                    return Err(OperatorFault::RenderRefused {
                        refusal: RenderRefusal::from(walk_err.to_string()),
                    });
                }
            };
            each(outcome)?;
        }
        Ok(())
    }
}

impl<'f, F> Resources for FileResources<'_, 'f, F>
where
    F: FactSource + ?Sized,
{
    type Render<'a>
        = StepRenderer<'a, 'f, F>
    where
        Self: 'a;

    fn path(&self, file: CellWord) -> TextBytes<'_> {
        let idx = usize::try_from(u64::from(file)).unwrap_or(usize::MAX);
        match self.paths.get(idx) {
            Some(path) => TextBytes::from(path.as_ref().as_bytes()),
            None => TextBytes::from(EMPTY_BYTES),
        }
    }

    fn capture_path(&self, file: CellWord) -> Result<CapturePath, OperatorFault> {
        let idx = usize::try_from(u64::from(file)).unwrap_or(usize::MAX);
        let Some(path) = self.paths.get(idx) else {
            return Err(OperatorFault::UnboundCaptureFile);
        };
        let owned: Arc<Path> = Arc::from(Path::new(path.as_ref()));
        Ok(ryo_operators::run::service::capture_path(owned))
    }

    fn absent_word(&self) -> TextId {
        self.absent
    }

    fn renderer(&mut self) -> Self::Render<'_> {
        StepRenderer {
            run_words: self.symbols,
            facts: self.facts,
            file_words: self.file_words,
        }
    }

    fn source(&self) -> OpenFileBytes<'_> {
        OpenFileBytes::from(<&[u8]>::from(self.source))
    }

    fn symbols(&mut self) -> &mut Dictionary {
        self.symbols
    }
}

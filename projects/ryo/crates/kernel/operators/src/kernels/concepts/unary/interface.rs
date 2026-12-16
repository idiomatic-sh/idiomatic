//! Execute the worker's bound unary operations over one live source and sink.
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::recipe::types::StepRecipe;
use crate::kernels::concepts::unary_binding::types::UnaryContext;
use crate::operator_catalog::concepts::capture_dictionary::interface::CaptureDictionaryServicePort;
use crate::operator_catalog::concepts::capture_dictionary::types::SlotOrdinal;
use crate::operator_catalog::concepts::capture_walk::types::{PathFragment, PatternFragment};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::occurrence_sink::interface::OccurrenceSinkServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use regex::bytes::Regex;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;

/// Disjoint reborrows of the bound ports for one item. Their lifetime ends before publication.
pub(crate) struct UnaryIo<
    'a,
    Source: TableReadServicePort,
    File: FileResourcesServicePort,
    Writer: RowWriteServicePort,
> {
    /// Primary table, shared for reads.
    pub(crate) source: &'a Source,
    /// This file's text dictionary and renderer.
    pub(crate) resources: &'a mut File,
    /// Exclusive result sink.
    pub(crate) writer: &'a mut Writer,
}

/// One borrow spans a complete invocation. No item can select a different reader or writer per row.
pub(crate) trait UnaryServicePort<'scan> {
    /// Selected instruments and dictionary.
    type Worker: ObservationServicePort + BindingWordsServicePort + GroupWorkerServicePort + 'scan;
    /// Primary table selected for this invocation.
    type Source: TableReadServicePort;
    /// Live render and text operations.
    type File: FileResourcesServicePort;
    /// The active dictionary and reusable path scratch for one capture step.
    type Captures<'a>: CaptureDictionaryServicePort
        + From<(
            &'a mut Self::File,
            PatternFragment<'a>,
            PathFragment<'a>,
            &'a [Option<SlotOrdinal>],
        )>
    where
        Self::File: 'a;
    /// A row callback borrows only its own file and compiled pattern.
    type Matches<'a, Emit>: OccurrenceSinkServicePort + From<(&'a Regex, &'a mut Self::File, Emit)>
    where
        Self::File: 'a,
        Emit: FnMut(&[CellWord]) -> Result<(), OperatorFault>;
    /// Output sink, including lazily opened writers.
    type Writer: RowWriteServicePort;
    /// The worker and its instruments outlive the dispatch.
    fn worker(&self) -> &'scan Self::Worker;
    /// Borrow the reader with the disjoint file state and output of this invocation.
    fn active_io(&mut self) -> UnaryIo<'_, Self::Source, Self::File, Self::Writer>;
    /// Write computed columns after the selected source prefix.
    fn execute_eager_unary(
        &mut self,
        operation: &OperatorCall,
        step: &StepRecipe,
        shape: &Shape,
    ) -> Result<(), OperatorFault>
    where
        Self::Writer: TableWriteServicePort;
    /// Execute a row-producing step and report its outcome to the worker.
    fn execute_unary(
        &mut self,
        ctx: &UnaryContext<'_>,
        operation: &OperatorCall,
        step: &StepRecipe,
    ) -> Result<(), OperatorFault>;
    /// Resolve and deduplicate the compiled projection.
    fn project_bound(&mut self, step: &StepRecipe) -> Result<(), OperatorFault>;
    /// Apply a text or pattern transformation using the active file.
    fn transform(
        &mut self,
        ctx: &UnaryContext<'_>,
        operation: &OperatorCall,
        step: &StepRecipe,
    ) -> Result<(), OperatorFault>;
}

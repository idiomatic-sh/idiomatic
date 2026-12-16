//! Execute the worker's bound unary operations over one live source and sink.
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::closure_kernel::interface::ClosureKernelServicePort;
use crate::kernels::concepts::cycles_kernel::interface::CyclesKernelServicePort;
use crate::kernels::concepts::follow_kernel::interface::FollowKernelServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::recipe::types::StepRecipe;
use crate::kernels::concepts::unary_binding::types::{UnaryContext, UnaryScratch};
use crate::kernels::schema::GraphScratch;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::{CyclesArguments, EdgeArguments};
use ryo_table::table::schema::Shape;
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
    /// Borrow the active unary session and exclusive graph storage together.
    type Graph<'a>: ClosureKernelServicePort<Arguments = EdgeArguments>
        + FollowKernelServicePort<Arguments = EdgeArguments>
        + CyclesKernelServicePort<Arguments = CyclesArguments>
        + From<(&'a mut Self, &'a mut GraphScratch)>
        + 'a
    where
        Self: 'a;
    /// Selected instruments and dictionary.
    type Worker: ObservationServicePort + BindingWordsServicePort + GroupWorkerServicePort + 'scan;
    /// Primary table selected for this invocation.
    type Source: TableReadServicePort;
    /// Live render and text operations.
    type File: FileResourcesServicePort;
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
        scratch: &mut UnaryScratch<'_>,
        operation: &OperatorCall,
        step: &StepRecipe,
    ) -> Result<(), OperatorFault>;
    /// Resolve and deduplicate the compiled projection.
    fn project_bound(
        &mut self,
        step: &StepRecipe,
        scratch: &mut UnaryScratch<'_>,
    ) -> Result<(), OperatorFault>;
    /// Apply a text or pattern transformation using the active file.
    fn transform(
        &mut self,
        ctx: &UnaryContext<'_>,
        operation: &OperatorCall,
        step: &StepRecipe,
    ) -> Result<(), OperatorFault>;
}

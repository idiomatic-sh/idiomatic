//! Execute the worker's bound unary operations over one live source and sink.
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::kernels::concepts::unary_binding::types::UnaryContext;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use ryo_table::table::schema::Shape;
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;

/// Disjoint reborrows of the bound ports for one item. Their lifetime ends before publication.
#[derive(Debug)]
pub struct UnaryIo<
    'a,
    Source: TableReadServicePort,
    File: FileResourcesServicePort,
    Writer: RowWriteServicePort,
> {
    /// Primary table, shared for reads.
    pub source: &'a Source,
    /// This file's text dictionary and renderer.
    pub resources: &'a mut File,
    /// Exclusive result sink.
    pub writer: &'a mut Writer,
}

/// One borrow spans a complete invocation. No item can select a different reader or writer per row.
pub trait UnaryServicePort<'scan> {
    /// Selected instruments and dictionary.
    type Worker: UnaryBindingServicePort + BindingWordsServicePort + 'scan;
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
    ///
    /// # Errors
    /// Rejects an incompatible operation, invalid pattern or failed column transform.
    fn execute_eager_unary(
        &mut self,
        operation: &OperatorCall,
        step: &PreparedStep,
        shape: &Shape,
    ) -> Result<(), OperatorFault>
    where
        Self::Writer: TableWriteServicePort;
    /// Execute a row-producing step and report its outcome to the worker.
    ///
    /// # Errors
    /// Returns the selected row operation’s binding or execution fault.
    fn execute_unary(
        &mut self,
        ctx: &UnaryContext<'_>,
        operation: &OperatorCall,
        step: &PreparedStep,
    ) -> Result<(), OperatorFault>;
    /// Resolve and deduplicate the compiled projection.
    ///
    /// # Errors
    /// Rejects an unbound projection or a fault writing distinct rows.
    fn project_bound(&mut self, step: &PreparedStep) -> Result<(), OperatorFault>;
    /// Apply a text or pattern transformation using the active file.
    ///
    /// # Errors
    /// Rejects unsupported operations, invalid bindings and failed text transforms.
    fn transform(
        &mut self,
        ctx: &UnaryContext<'_>,
        operation: &OperatorCall,
        step: &PreparedStep,
    ) -> Result<(), OperatorFault>;
}

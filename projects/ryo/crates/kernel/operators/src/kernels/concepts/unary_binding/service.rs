//! Retain the caller's symbols and instruments across active table loans.
use super::interface::{UnaryBindingServicePort, UnaryDispatchServicePort};
use super::types::{UnaryContext, UnaryScratch, UnaryStep};
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::render_syntax_kernel::interface::RenderSyntaxKernelServicePort as _;
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::RenderSyntaxArguments;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;

/// Immutable inputs reused by all unary calls.
#[derive(Clone)]
pub(super) struct UnaryBindingService<I, W> {
    /// Record operations on the caller's observer.
    instruments: I,
    /// Resolve and intern literals through the selected vocabulary.
    words: W,
}

impl<I: Instruments, W: InternServicePort> UnaryBindingService<I, W> {
    /// Keep the observer and dictionary selected by this worker.
    pub(super) const fn new(instruments: I, words: W) -> Self {
        Self { instruments, words }
    }
}

impl<I: Instruments, W: InternServicePort> ObservationServicePort for UnaryBindingService<I, W> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}

impl<I: Instruments, W: InternServicePort> BindingWordsServicePort for UnaryBindingService<I, W> {
    type Words = W;
    fn literals(&self) -> &W {
        &self.words
    }
}

impl<I: Instruments, W: InternServicePort> UnaryBindingServicePort for UnaryBindingService<I, W> {
    fn unary<'scan, Source, File, Writer>(
        &'scan self,
        source: &'scan Source,
        file: &'scan mut File,
        writer: &'scan mut Writer,
        scratch: UnaryScratch<'scan>,
    ) -> impl UnaryDispatchServicePort<Writer = Writer> + 'scan
    where
        Source: TableReadServicePort,
        File: FileResourcesServicePort,
        Writer: RowWriteServicePort,
    {
        (
            crate::kernels::concepts::unary::factory::new(self, source, file, writer),
            scratch,
        )
    }
}

impl<'scan, Writer: RowWriteServicePort, T: UnaryServicePort<'scan, Writer = Writer>>
    UnaryDispatchServicePort for (T, UnaryScratch<'scan>)
{
    type Writer = Writer;
    fn render(mut self, args: &RenderSyntaxArguments, shape: &Shape) -> Result<(), OperatorFault>
    where
        Writer: TableWriteServicePort,
    {
        self.0.render_syntax(args, shape)
    }
    fn columns(mut self, step: UnaryStep<'_>, shape: &Shape) -> Result<(), OperatorFault>
    where
        Writer: TableWriteServicePort,
    {
        self.0
            .execute_eager_unary(step.operation, step.recipe, shape)
    }
    fn rows(
        mut self,
        step: UnaryStep<'_>,
        context: &UnaryContext<'_>,
    ) -> Result<(), OperatorFault> {
        self.0
            .execute_unary(context, &mut self.1, step.operation, step.recipe)
    }
}

//! Select a unary worker before its operation starts.
use super::interface::UnaryServicePort;
use super::service::UnaryService;
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::graph_traversal::interface::GraphTraversalServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::kernels::concepts::unary_binding::types::UnaryScratch;
use crate::kernels::concepts::unary_loan::interface::{
    UnaryInputs, UnaryInputsServicePort, UnaryLoanServicePort,
};
use crate::operator_catalog::concepts::projection_binding::interface::ProjectionBindingServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use instrumentation::Instruments;
use ryo_table::table_read::interface::TableReadServicePort;

/// Keep the caller's recorder and word binding for the lifetime of the opened tables.
pub(crate) fn new<'a, I, Worker, Source, File, Writer>(
    owner: &'a Worker,
    source: &'a Source,
    file: &'a mut File,
    writer: &'a mut Writer,
    scratch: UnaryScratch<'a>,
) -> impl UnaryServicePort<'a, Worker = Worker, Source = Source, File = File, Writer = Writer>
+ GraphTraversalServicePort<'a, Kit = I>
+ 'a
where
    I: Instruments,
    Worker: UnaryBindingServicePort<Kit = I> + BindingWordsServicePort,
    Worker::Groups: ProjectionBindingServicePort,
    Source: TableReadServicePort,
    File: FileResourcesServicePort,
    Writer: RowWriteServicePort,
{
    UnaryService::new(
        owner.operation_observer(),
        owner,
        source,
        file,
        writer,
        scratch,
    )
}

impl<'a, Loan> UnaryLoanServicePort<'a> for Loan
where
    Loan: UnaryInputsServicePort<
            'a,
            Worker: UnaryBindingServicePort<Groups: ProjectionBindingServicePort>
                        + BindingWordsServicePort,
            Source: TableReadServicePort,
            File: FileResourcesServicePort,
        >,
{
    fn open(self) -> impl UnaryServicePort<'a, Writer = Self::Writer> + 'a {
        let UnaryInputs {
            owner,
            source,
            file,
            writer,
            scratch,
        } = self.into_inputs();
        new(owner, source, file, writer, scratch)
    }
}

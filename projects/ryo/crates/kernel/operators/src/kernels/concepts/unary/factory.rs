//! Select a unary worker before its operation starts.
use super::service::UnaryService;
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::graph_read_binding::interface::GraphReadBindingServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::unary_binding::types::UnaryScratch;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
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
) -> UnaryService<'a, I, Worker, Source, File, Writer>
where
    I: Instruments,
    Worker: ObservationServicePort<Kit = I>
        + BindingWordsServicePort
        + GroupWorkerServicePort
        + GraphReadBindingServicePort,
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

impl<
    'a,
    Worker: ObservationServicePort
        + BindingWordsServicePort
        + GroupWorkerServicePort
        + GraphReadBindingServicePort,
    Source: TableReadServicePort,
    File: FileResourcesServicePort,
    Writer: RowWriteServicePort,
>
    From<(
        &'a Worker,
        &'a Source,
        &'a mut File,
        &'a mut Writer,
        UnaryScratch<'a>,
    )> for UnaryService<'a, Worker::Kit, Worker, Source, File, Writer>
{
    fn from(
        (worker, source, file, writer, scratch): (
            &'a Worker,
            &'a Source,
            &'a mut File,
            &'a mut Writer,
            UnaryScratch<'a>,
        ),
    ) -> Self {
        new(worker, source, file, writer, scratch)
    }
}

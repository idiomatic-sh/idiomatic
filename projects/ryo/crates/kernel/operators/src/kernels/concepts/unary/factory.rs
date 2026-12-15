//! Select a unary worker before its operation starts.
use super::interface::UnaryServicePort;
use super::service::UnaryService;
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments;
use ryo_table::table_read::interface::TableReadServicePort;

/// Keep the caller's recorder and word binding for the lifetime of the opened tables.
pub(crate) fn new<'a, I, Worker, Source, File, Writer>(
    owner: &'a Worker,
    source: &'a Source,
    file: &'a mut File,
    writer: &'a mut Writer,
) -> impl UnaryServicePort<'a, Writer = Writer> + 'a
where
    I: Instruments,
    Worker: ObservationServicePort<Kit = I> + BindingWordsServicePort,
    Source: TableReadServicePort,
    File: FileResourcesServicePort,
    Writer: RowWriteServicePort,
{
    UnaryService::new(owner.operation_observer(), owner, source, file, writer)
}

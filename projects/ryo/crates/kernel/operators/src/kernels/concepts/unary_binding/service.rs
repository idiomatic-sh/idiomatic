//! Retain the caller's symbols and instruments across active table loans.
use super::interface::UnaryBindingServicePort;
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::unary::service::UnaryService;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table_read::interface::TableReadServicePort;

/// Immutable inputs reused by all unary calls.
#[derive(Clone)]
pub(super) struct UnaryBindingService<I, W, G> {
    /// Record operations on the caller's observer.
    instruments: I,
    /// Resolve and intern literals through the selected vocabulary.
    words: W,
    /// Worker grouping strategy.
    groups: G,
}

impl<I: Instruments, W: InternServicePort, G: RowGroupsServicePort> UnaryBindingService<I, W, G> {
    /// Keep the observer and dictionary selected by this worker.
    pub(super) const fn new(instruments: I, words: W, groups: G) -> Self {
        Self {
            instruments,
            words,
            groups,
        }
    }
}

impl<I: Instruments, W: InternServicePort, G: RowGroupsServicePort> ObservationServicePort
    for UnaryBindingService<I, W, G>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}

impl<I: Instruments, W: InternServicePort, G: RowGroupsServicePort> BindingWordsServicePort
    for UnaryBindingService<I, W, G>
{
    type Words = W;
    fn literals(&self) -> &W {
        &self.words
    }
}

impl<I: Instruments, W: InternServicePort, G: RowGroupsServicePort> UnaryBindingServicePort
    for UnaryBindingService<I, W, G>
{
    type Dispatch<'scan, Source, File, Writer>
        = UnaryService<'scan, I, Self, Source, File, Writer>
    where
        Self: 'scan,
        Source: TableReadServicePort + 'scan,
        File: FileResourcesServicePort + 'scan,
        Writer: RowWriteServicePort + 'scan;
}

impl<I: Instruments, W, G: RowGroupsServicePort> GroupWorkerServicePort
    for UnaryBindingService<I, W, G>
{
    type Groups = G;
    fn row_groups(&self) -> &Self::Groups {
        self.instruments.measure_leaf(
            concat!(module_path!(), stringify!(::row_groups)).into(),
            || &self.groups,
        )
    }
}

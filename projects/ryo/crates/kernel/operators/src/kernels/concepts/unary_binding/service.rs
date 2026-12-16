//! Retain the caller's symbols and instruments across active table loans.
use super::interface::UnaryBindingServicePort;
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::unary::service::UnaryDispatchService;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table_read::interface::TableReadServicePort;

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
    type Dispatch<'scan, Source, File, Writer>
        = UnaryDispatchService<'scan, Self, Source, File, Writer>
    where
        Self: 'scan,
        Source: TableReadServicePort + 'scan,
        File: FileResourcesServicePort + 'scan,
        Writer: RowWriteServicePort + 'scan;
}

//! Open the selected per-language reader for one scan worker.
use instrumentation::Instruments;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::typed_reader::interface::TypedReaderServicePort as TypedReader;
/// Opens the registered language reader for a claimed language ordinal.
pub trait WholeFileOpenersServicePort {
    /// Kit selected for this worker and its typed reader.
    type Instruments: Instruments;
    /// A reader retaining its typed walk state across files.
    type Reader<'s>: TypedReader + 's
    where
        Self: 's;

    /// Opens one reader for the claimed language.
    fn open(&self, number: LanguageNumber) -> Self::Reader<'_>;
}

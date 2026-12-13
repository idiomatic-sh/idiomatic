//! Per-language readers retained by a scan worker.

use ryo_language::{LanguageNumber, TypedReader};

/// Opens the registered language reader for a claimed language ordinal.
pub trait WholeFileOpeners {
    /// Kit selected for this worker and its typed reader.
    type Instruments: instrumentation::Instruments;
    /// A reader retaining its typed walk state across files.
    type Reader<'s>: TypedReader<Instruments = Self::Instruments> + 's
    where
        Self: 's;

    /// Opens one reader for the claimed language.
    fn open(&self, number: LanguageNumber) -> Self::Reader<'_>;
}

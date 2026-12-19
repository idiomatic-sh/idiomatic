//! Emit optional primitive-literal properties from parser-owned payloads.
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::literal_facts::interface::LiteralProjectionServicePort as _;
use crate::domain::model_view::types::PythonFile;
use ryo_language::LiteralProperties;

/// The optional Python primitive-literal reader.
pub(super) struct LiteralPropertiesItem<I, W> {
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<I, W> LiteralPropertiesItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    LiteralPropertiesItem<I, W: LiteralFactsServicePort> => LiteralProperties, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            W::Projection::from((&owner.writer,rows)).literal_properties_rows(&file.syntax, &mut file.model.words.get_mut().fixed, words);
        }
}

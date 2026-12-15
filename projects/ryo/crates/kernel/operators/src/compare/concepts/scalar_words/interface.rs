//! The text dictionary and path capabilities used while evaluating scalars.
use crate::file_resources::interface::FileResourcesServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::table::types::CellWord;

/// Worker data read or written while evaluating a scalar expression.
pub(crate) trait ScalarWordsServicePort {
    /// Read the current file's path bytes.
    fn path(&self, file: CellWord) -> TextBytes<'_>;
    /// Retain a spelling in the worker dictionary.
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId;
    /// Resolve a symbol or retain text produced by this expression.
    fn symbols(&self) -> &Dictionary;
}

impl<R: FileResourcesServicePort> ScalarWordsServicePort for R {
    fn path(&self, file: CellWord) -> TextBytes<'_> {
        FileResourcesServicePort::path(self, file)
    }
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId {
        FileResourcesServicePort::intern_word(self, text)
    }
    fn symbols(&self) -> &Dictionary {
        FileResourcesServicePort::words(self)
    }
}

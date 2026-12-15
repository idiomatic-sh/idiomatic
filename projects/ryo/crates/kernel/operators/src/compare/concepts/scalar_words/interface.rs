//! The text dictionary and path capabilities used while evaluating scalars.
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::CellWord;

/// Worker data read or written while evaluating a scalar expression.
pub(crate) trait ScalarWordsServicePort {
    /// Read the current file's path bytes.
    fn path(&self, file: CellWord) -> TextBytes<'_>;
    /// Retain a spelling in the worker dictionary.
    fn intern_word(&mut self, text: TextBytes<'_>) -> ryo_symbols::lookup::types::TextId;
    /// Resolve a symbol or retain text produced by this expression.
    fn symbols(&mut self) -> &mut ryo_symbols::intern::types::Dictionary;
}

impl<R: crate::run::concepts::resources::interface::Resources> ScalarWordsServicePort for R {
    fn path(&self, file: CellWord) -> TextBytes<'_> {
        crate::run::concepts::resources::interface::Resources::path(self, file)
    }
    fn intern_word(&mut self, text: TextBytes<'_>) -> ryo_symbols::lookup::types::TextId {
        crate::run::concepts::resources::interface::Resources::intern_word(self, text)
    }
    fn symbols(&mut self) -> &mut ryo_symbols::intern::types::Dictionary {
        crate::run::concepts::resources::interface::Resources::symbols(self)
    }
}

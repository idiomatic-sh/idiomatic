//! Shared worker fixture for comparator unit tests.
use crate::{
    operator_catalog::errors::OperatorFault, run::interface::RenderRows, run::interface::Resources,
    run::types::CapturePath, run::types::OpenFileBytes, run::types::RenderOutcome,
    run::types::RenderRequest,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId, TextLookup};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellWord, DirectSlice, RowNumber};

/// Literal expressions never request a table cursor or a rendered document.
#[derive(Clone, Copy)]
pub(super) enum Unread {}
impl ColumnRead for Unread {
    fn at(&self, _row: RowNumber) -> CellWord {
        match *self {}
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}
impl RenderRows for Unread {
    fn render<'a>(
        &mut self,
        _requests: impl Iterator<Item = RenderRequest<'a>>,
        _each: impl FnMut(RenderOutcome) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault> {
        match *self {}
    }
}
/// A worker that supplies the real symbol spelling for every interned word.
pub(super) struct Worker<Words>(Dictionary, Words);
impl<Words: InternServicePort> Worker<Words> {
    /// Start with the standard reserved IDs and no ordinary words.
    pub(super) fn empty(dictionaries: Words) -> Self {
        Self(
            dictionaries.layer(&FrozenDictionary::default()),
            dictionaries,
        )
    }
}
impl<Words: InternServicePort> Resources for Worker<Words> {
    fn find_word(&self, text: TextBytes<'_>) -> TextLookup {
        self.1.find(&self.0, text)
    }
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId {
        self.1.intern(&mut self.0, text)
    }
    fn words(&self) -> &Dictionary {
        &self.0
    }

    type Render<'a> = Unread;
    fn path(&self, _file: CellWord) -> TextBytes<'_> {
        panic!("no path operand")
    }
    fn capture_path(&self, _file: CellWord) -> Result<CapturePath, OperatorFault> {
        panic!("no captures")
    }
    fn absent_word(&self) -> TextId {
        panic!("no absent-word lookup")
    }
    fn renderer(&mut self) -> Self::Render<'_> {
        panic!("scalar comparison cannot render")
    }
    fn source(&self) -> OpenFileBytes<'_> {
        panic!("scalar comparison cannot read the source file")
    }
    fn symbols(&mut self) -> &mut Dictionary {
        &mut self.0
    }
}

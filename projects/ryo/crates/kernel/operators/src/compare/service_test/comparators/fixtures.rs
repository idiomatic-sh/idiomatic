//! Shared worker fixture for comparator unit tests.
use crate::{OperatorFault, RenderOutcome, RenderRequest, RenderRows, Resources};
use ryo_symbols::{Dictionaries as _, DictionaryFactory};
use ryo_symbols::{Dictionary, FrozenDictionary, TextBytes, TextId};
use ryo_table::{CellWord, ColumnRead, RowNumber};

/// Literal expressions never request a table cursor or a rendered document.
#[derive(Clone, Copy)]
pub(super) enum Unread {}
impl ColumnRead for Unread {
    fn at(&self, _row: RowNumber) -> CellWord {
        match *self {}
    }
    fn direct_slice(&self) -> ryo_table::DirectSlice<'_> {
        ryo_table::DirectSlice::Translated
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
pub(super) struct Worker(Dictionary<instrumentation::Off>);
impl Worker {
    /// Start with the standard reserved IDs and no ordinary words.
    pub(super) fn empty() -> Self {
        Self(DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default()))
    }
}
impl Resources for Worker {
    type Instruments = instrumentation::Off;
    type Render<'a> = Unread;
    fn path(&self, _file: CellWord) -> TextBytes<'_> {
        panic!("no path operand")
    }
    fn capture_path(&self, _file: CellWord) -> Result<crate::CapturePath, OperatorFault> {
        panic!("no captures")
    }
    fn absent_word(&self) -> TextId {
        panic!("no absent-word lookup")
    }
    fn renderer(&mut self) -> Self::Render<'_> {
        panic!("scalar comparison cannot render")
    }
    fn source(&self) -> crate::OpenFileBytes<'_> {
        panic!("scalar comparison cannot read the source file")
    }
    fn symbols(&mut self) -> &mut Dictionary<Self::Instruments> {
        &mut self.0
    }
}

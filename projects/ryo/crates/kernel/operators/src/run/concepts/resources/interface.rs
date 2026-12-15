//! Read-only file data, per-file rendering and worker symbol access.
use super::types::{CapturePath, OpenFileBytes, RenderOutcome, RenderRequest};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::table::types::CellWord;

/// What a kernel borrows from the engine besides rows: the complete inventory.
pub trait Resources {
    /// Renderer borrowed for one batch of rows.
    type Render<'a>: RenderRows
    where
        Self: 'a;
    /// Borrow the spelling of a file identifier.
    fn path(&self, file: CellWord) -> TextBytes<'_>;
    /// Resolve a path for matching capture rows.
    ///
    /// # Errors
    /// Returns the provider fault when this file has no readable capture path.
    fn capture_path(&self, file: CellWord) -> Result<CapturePath, OperatorFault>;
    /// Return the dictionary’s absent-word ID.
    fn absent_word(&self) -> TextId;
    /// Borrow the syntax renderer for this batch.
    fn renderer(&mut self) -> Self::Render<'_>;
    /// Borrow the open file’s original bytes.
    fn source(&self) -> OpenFileBytes<'_>;
    /// Resolve a spelling in the worker dictionary.
    fn find_word(&self, text: TextBytes<'_>) -> TextLookup;
    /// Retain a spelling in the worker dictionary.
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId;
    /// Read the worker’s dictionary without mutating it.
    fn words(&self) -> &Dictionary;
    /// Borrow the dictionary for preparing a kernel.
    fn symbols(&mut self) -> &mut Dictionary;
}
/// Renders syntax with the caller’s per-file resources.
pub trait RenderRows {
    /// Supply each request’s outcome in the submitted order.
    ///
    /// # Errors
    /// Returns an error if rendering fails or the row consumer rejects a result.
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
        each: impl FnMut(RenderOutcome) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault>;
}

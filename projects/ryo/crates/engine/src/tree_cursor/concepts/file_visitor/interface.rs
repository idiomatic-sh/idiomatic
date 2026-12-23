//! Traversal of a single file.
use crate::tree_cursor::schema::FileSelection;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{NameText, connection::errors::WalkError};
/// Per-file visitor state shared with the parser.
pub trait FileVisitorServicePort: TreeConsumerServicePort {
    /// Select before opening a parse.
    /// # Errors
    /// Returns the visitor refusal.
    fn select_file(&mut self, file: NameText<'_>) -> Result<FileSelection, WalkError>;
    /// Publish zero visits if no parse was delivered.
    fn finish_file(&self);
}

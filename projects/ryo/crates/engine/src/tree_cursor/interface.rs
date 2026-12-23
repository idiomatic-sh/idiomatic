//! Bound cursor operation.
use ryo_language::{NameText, connection::errors::WalkError};
/// Bytes borrowed from a single file.
type Source<'a> = &'a [u8];
/// Single-owner preorder traversal.
pub trait TreeCursorServicePort {
    /// Select, parse and visit one file.
    /// # Errors
    /// Propagates parser and visitor failures.
    fn walk_file(&mut self, file: NameText<'_>, source: Source<'_>) -> Result<(), WalkError>;
}

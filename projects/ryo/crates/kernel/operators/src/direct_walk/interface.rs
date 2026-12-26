//! Per-directory and per-file entry contract for production-only tree traversal.

use super::schema::WalkAction;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::{NameText, SyntaxAcceptance};

/// Parser, reusable worker storage, and visitor bound for repeated file walks.
pub trait DirectWalkServicePort {
    /// Gate an entire directory subtree before listing or reading its files.
    ///
    /// # Errors
    /// Propagates visitor failure.
    fn enter_directory(&mut self, directory: NameText<'_>) -> Result<WalkAction, WalkError>;

    /// Gate parsing by path, then parse once and walk productions in preorder.
    ///
    /// # Errors
    /// Propagates parser or visitor failure after emitting file counts.
    fn walk_file(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError>;
}

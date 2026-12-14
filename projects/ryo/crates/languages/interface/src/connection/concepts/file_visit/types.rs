//! The syntax tree, request and typed model for one file.

use crate::connection::types::WalkRequest;
use core::fmt;
use ryo_tree::FileTree;

/// Parsed syntax with an owned model or a short borrow for the visitor.
pub struct ParsedFile<'file, I, M> {
    /// Syntax columns for the completed file.
    pub tree: &'file FileTree<I>,
    /// Identifies the parsed input without copying source bytes.
    pub request: WalkRequest<'file>,
    /// The provider's typed file state, available for lazy reads during this visit.
    pub model: M,
}

impl<I, M> fmt::Debug for ParsedFile<'_, I, M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(ParsedFile))
            .field(stringify!(file), &self.request.file)
            .field(stringify!(path), &self.request.path)
            .finish_non_exhaustive()
    }
}

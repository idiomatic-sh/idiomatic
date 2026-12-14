//! Borrowed file data and the downstream fact view.

use crate::author::types::{ByteSlice, SourcePath};
use crate::connection::interface::FactSource;
use crate::connection::types::WalkRequest;
use core::fmt;
use ryo_relations::FileId;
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

/// File and its fact source lent to the engine consumer.
pub struct FileFacts<'f, I, F>
where
    F: FactSource<Instruments = I>,
{
    /// Finished file tree written by the walk.
    pub tree: &'f FileTree<I>,
    /// Raw source bytes of the file.
    pub source: ByteSlice<'f>,
    /// File identifier in the run.
    pub file: FileId,
    /// Repository-relative path of the file.
    pub path: SourcePath<'f>,
    /// Lent fact source over the language's per-file state.
    pub facts: &'f mut F,
}

impl<I, F> fmt::Debug for FileFacts<'_, I, F>
where
    F: FactSource<Instruments = I>,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(FileFacts))
            .field(stringify!(file), &self.file)
            .field(stringify!(path), &self.path)
            .finish_non_exhaustive()
    }
}

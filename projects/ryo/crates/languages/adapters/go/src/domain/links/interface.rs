//! Contract for the `links` domain concept.

use super::types::{Linked, PackageImportLink, UnlinkedFile};
use crate::domain::fact_notes::types::Note;
use crate::domain::modules::types::{Cause, GoModules};
use ryo_language::{ByteSpan, FilePath};

/// Operations for resolving cross-file Go package import links.
pub(crate) trait Links {
    /// Project the rows of the resulting model on demand.
    type Projection: LinkProjection;
    /// Computes all cross-file source dependencies and unlinked files for the run.
    fn linked(&self, files: &[FilePath], notes: &[Option<Note>], modules: GoModules) -> Linked;
}

/// Relate unresolved imports and their spellings back to the file.
pub(crate) trait LinkProjection {
    /// Returns the byte span of an import link.
    fn link_span(&self, link: &PackageImportLink) -> ByteSpan;
    /// Returns the partial-read cause for an unlinked file.
    fn cause_of(&self, unresolved: &UnlinkedFile) -> Cause;
}

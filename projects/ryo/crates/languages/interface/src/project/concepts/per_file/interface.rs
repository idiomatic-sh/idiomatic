//! Operations of a reader that can resolve one project file in isolation.

use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{Bytes, ObservedEntries, ProjectEntries};
use crate::connection::concepts::manifest::types::{PerFileSupport, ProjectRequest, Resolved};
use crate::connection::errors::ProjectError;
use ryo_relations::{FileId, Relation, RowWriter};

/// Optional per-file project reader implemented only by languages that can resolve
/// project relations for one file alone during a file visit.
pub trait PerFileProject: Send + Sync {
    /// Static per-file resolution support declared by this reader.
    const SUPPORT: PerFileSupport;

    /// Static project relations resolved per-file by this reader (`&[]` when unsupported).
    const RELATIONS: &'static [Relation];

    /// Appends candidate entry paths needed for one file's project relations.
    fn file_entries(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        bytes: &Bytes,
        out: &mut ProjectEntries,
    );

    /// Writes one project file's rows into `rows`.
    ///
    /// # Errors
    ///
    /// Returns `ProjectError::{Context, Manifest}` on failure.
    fn file_rows(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        bytes: &Bytes,
        observed: &ObservedEntries,
        symbols: &mut Symbols,
        rows: &mut impl RowWriter,
    ) -> Result<Resolved, ProjectError>;
}

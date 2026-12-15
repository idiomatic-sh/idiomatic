//! Bind path spelling, traversal and row encoding once for the Rust worker.
use super::interface::ReferencesServicePort;
use super::service::ReferencesService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::{Cells, ElementReads, Instruments, Names};

/// Use the same lexical owners and file symbols for calls, attributes and references.
pub(crate) fn new(
    instruments: impl Instruments,
    view: impl FileViewServicePort + Clone + Send + Sync,
    elements: impl ElementReads + Clone + Send + Sync,
    cells: impl Cells + Clone + Send + Sync,
    names: impl Names + Clone + Send + Sync,
    scopes: impl ScopesServicePort + Clone + Send + Sync,
) -> impl ReferencesServicePort + Clone + Send + Sync {
    ReferencesService::new(instruments, view, elements, cells, names, scopes)
}

//! Resolved project facts lent to manifest readers.

use crate::domain::links::types::Linked;
use ryo_language::{NameText, Symbol, Symbols};

/// Project symbol interning selected by the provider for source-free names.
pub(crate) type ProjectName = fn(&mut Symbols, NameText<'_>) -> Symbol;

/// The result of resolving a single project.
#[derive(Debug)]
pub(crate) struct ProjectData {
    /// Resolved imports and their workspace.
    pub(crate) linked: Linked,
    /// Project dictionary writer for manifest spellings.
    pub(crate) named: ProjectName,
}

//! Synthetic pack bundle built for judging a standalone checked query.

use crate::lower::types::DeclaredShape;
use crate::lower::types::PackPrograms;

/// Synthetic pack and declared relation shapes constructed from a checked query.
#[derive(Debug)]
pub struct JudgePack {
    /// Single-rule pack built from the checked query root and fragments.
    pub pack: PackPrograms,
    /// Declared relation shapes copied from the checked query.
    pub declared: Vec<DeclaredShape>,
}

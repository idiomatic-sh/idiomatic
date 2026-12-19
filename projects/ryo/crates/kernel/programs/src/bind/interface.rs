//! Use-case contract for owner-side binding of loaded programs.
use crate::bind::types::{BindRequest, BoundPrograms};
use crate::load::types::Programs;
use ryo_symbols::intern::types::Dictionary;

/// Prepares the actual bindings of one compatible load and language on the owner.
pub trait BindServicePort: Send + Sync {
    /// Merges the selected bindings, interning crossing keys in the lent owner dictionary.
    fn bind(
        &self,
        programs: &Programs,
        request: BindRequest<'_>,
        words: &mut Dictionary,
    ) -> BoundPrograms;
}

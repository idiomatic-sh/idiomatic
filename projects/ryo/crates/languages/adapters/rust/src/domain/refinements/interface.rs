//! Contract for the `refinements` domain concept.

use crate::domain::refinements::types::Declared;

/// Operations provided by the `refinements` domain concept.
pub(crate) trait Refinements {
    /// What a declaration is in Rust's own words: text that leaves the engine.
    fn refinement_name(&self, declared: Declared) -> ryo_language::NameText<'static>;

    /// What a parameter is in Rust's own words: the receiver of a method.
    fn receiver_name(&self) -> ryo_language::NameText<'static>;

    /// What a parameter is in Rust's own words: one passed by position.
    fn positional_name(&self) -> ryo_language::NameText<'static>;

    /// What a parameter is in Rust's own words: the C-variadic `...` that takes the arguments left over.
    fn variadic_name(&self) -> ryo_language::NameText<'static>;
}

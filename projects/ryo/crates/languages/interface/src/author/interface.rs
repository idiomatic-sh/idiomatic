//! Choose a language authoring dependency with the caller's instruments.
use super::concepts::decoded::interface::Decoded;

/// Each selector consumes the binding and constructs only its own component.
pub trait AuthorInputsServicePort {
    /// Interpret decoded properties and format binary64 spellings.
    fn decoded(self) -> impl Decoded + Send + Sync + 'static;
}

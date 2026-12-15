//! Select the dictionary used while binding expressions.
use ryo_symbols::intern::interface::InternServicePort;
/// Word operations selected by the owner at construction.
pub(crate) trait BindingWordsServicePort {
    /// Dictionary service for binding and lookup.
    type Words: InternServicePort;
    /// Borrow the service installed on the owner.
    fn literals(&self) -> &Self::Words;
}

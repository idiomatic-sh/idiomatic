//! Select the dictionary used while binding expressions.
/// Word operations selected by the owner at construction.
pub(crate) trait SelectBindingServicePort {
    /// Dictionary service for binding and lookup.
    type Words: ryo_symbols::intern::interface::InternServicePort;
    /// Borrow the service installed on the owner.
    fn literals(&self) -> &Self::Words;
}

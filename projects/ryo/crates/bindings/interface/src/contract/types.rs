//! Passive verifier handle binding a `QueryBindingServicePort` for contract checks.

/// Contract verifier wrapping one borrowed `QueryBindingServicePort` adapter.
#[derive(Debug)]
pub struct BindingContractVerifier<'a, B> {
    /// Borrowed binding adapter under contract verification.
    pub(super) binding: &'a B,
}

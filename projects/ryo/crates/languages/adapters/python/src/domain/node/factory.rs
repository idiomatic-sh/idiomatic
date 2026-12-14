//! Construct the syntax reader selected by the Python provider.

/// Bind the node implementation used in the provider's indexed file type.
pub(crate) const fn new() -> super::service::NodeService {
    super::service::NodeService
}

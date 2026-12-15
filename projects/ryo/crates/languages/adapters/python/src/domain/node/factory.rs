//! Construct the syntax reader selected by the Python provider.
use super::service::NodeService;

/// Bind the node implementation used in the provider's indexed file type.
pub(crate) const fn new() -> NodeService {
    NodeService
}

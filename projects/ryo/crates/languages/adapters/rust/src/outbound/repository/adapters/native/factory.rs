//! Bind the `native` adapter to the Rust provider.
use super::adapter::RepositoryNativeAdapter;
use crate::outbound::repository::interface::RepositoryOutboundPort;
use ryo_language::Instruments;
use ryo_language::author::types::RootPath;

/// The `native` repository adapter: the files of the machine below `root`, the root of the run's repository.
#[must_use = "wire the adapter into its consumer"]
pub(crate) fn new(kit: impl Instruments, root: RootPath) -> impl RepositoryOutboundPort {
    RepositoryNativeAdapter::new(kit, root)
}

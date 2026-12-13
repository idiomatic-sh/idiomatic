//! Builds the repository adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes: settings, the connection or client the edge
//! opened, shared caches. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

use ryo_language::RootPath;

/// The `native` repository adapter: the files of the machine below `root`, the root of the run's repository.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn native<I>(
    instruments: I,
    root: RootPath,
) -> impl crate::outbound::repository::interface::RepositoryOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapters::native::adapter::RepositoryNativeAdapter::new(instruments, root)
}

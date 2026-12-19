//! Construct the programs adapter behind the load port.

use super::adapter::LoadProgramsAdapter;
use super::types::ResolvedPackCache;
use super::writer;
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::load::types::{
    LoadBuildIdentity, LoadGroup, LoadGroupKey, LoadPackBytes, LoadPackFault, PackCachePolicy,
    PackKeyBytes,
};
use instrumentation::Instruments;
use ryo_programs::load::types::{LoadRequest, LoadedRules, Programs};

/// Bind the caller's compilation closure, cache policy, codec closures, and recorder to the programs adapter.
#[must_use = "use the constructed load port"]
pub(crate) fn new<L, K, E, D, I>(
    loader: L,
    policy: PackCachePolicy,
    key_of: K,
    encode: E,
    decode: D,
    instruments: I,
) -> impl LoadOutboundPort
where
    L: Fn(LoadRequest<'_>) -> LoadedRules + Send + Sync,
    K: Fn(&LoadBuildIdentity, &LoadGroup<'_>) -> PackKeyBytes + Send + Sync,
    E: Fn(&LoadBuildIdentity, LoadGroupKey, &Programs) -> Result<LoadPackBytes, LoadPackFault>
        + Send
        + Sync,
    D: Fn(LoadPackBytes, &LoadBuildIdentity, LoadGroupKey) -> Result<Programs, LoadPackFault>
        + Send
        + Sync,
    I: Instruments,
{
    let cache = match policy {
        PackCachePolicy::Disabled => None,
        PackCachePolicy::Enabled(location) => {
            writer::resolve_pack_build(&location.build).map(|build| ResolvedPackCache {
                directory: location.directory,
                build,
            })
        }
    };
    LoadProgramsAdapter::new(loader, cache, key_of, encode, decode, instruments)
}

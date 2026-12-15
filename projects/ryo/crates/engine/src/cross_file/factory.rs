//! Construct the component behind its contract.
use super::interface::CrossFileServicePort;
use super::service::{CrossFileEnv, CrossFileParts, CrossFileService};
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
/// Bind the configured coordinator and worker policies.
pub(crate) fn new<E>(
    parts: CrossFileParts<E>,
) -> impl CrossFileServicePort<
    Store = <E::Stores as StoreFactory>::Store,
    Stores = E::Stores,
    Host = E::Host,
    Instruments = E::Instruments,
    Dictionaries = E::Dictionaries,
    Symbols = E::Symbols,
    Projector = E::Projector,
>
where
    E: CrossFileEnv,
{
    CrossFileService::new(parts)
}

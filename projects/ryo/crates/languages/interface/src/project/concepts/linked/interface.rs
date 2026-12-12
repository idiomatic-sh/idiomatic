//! Statically dispatched manifest reader for one relation and derived model.

use crate::connection::concepts::manifest::types::ManifestReader;
use instrumentation::Instruments;

/// A relation's reader supplies its entry point at the declaring item.
/// The registered route keeps the SDK's original reader when no item is selected.
pub trait ManifestRoute<R, D>
where
    R: ryo_relations::RelationsItem,
    ryo_relations::CatalogMembership: From<[R; 0]>,
{
    /// Run the selected reader with the kit supplied by the linked project.
    fn emit<I, F>(&self, instruments: &I, registered: &ManifestReader<R, D>, emit: F)
    where
        I: Instruments,
        F: FnOnce(&ManifestReader<R, D>);
}

//! Composition constructor for [`OperatorCodecServicePort`].

use super::interface::OperatorCodecServicePort;
use super::service::OperatorCodecService;
use crate::domain::pack_cache::concepts::pack_relations::interface::PackRelationsServicePort;
use crate::domain::pack_cache::concepts::pack_wire::interface::PackWireServicePort;
use instrumentation::Instruments;

/// Construct an [`OperatorCodecServicePort`] bound to the wire codec, relation catalog, and recorder.
pub(crate) fn new<W, C, I>(
    wire: W,
    catalog: C,
    instruments: I,
) -> impl OperatorCodecServicePort<Instruments = I> + Clone
where
    W: PackWireServicePort<Instruments = I> + Clone,
    C: PackRelationsServicePort,
    I: Instruments,
{
    OperatorCodecService::new(wire, catalog, instruments)
}

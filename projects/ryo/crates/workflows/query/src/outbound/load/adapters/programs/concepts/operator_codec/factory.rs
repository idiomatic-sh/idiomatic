//! Composition constructor for [`OperatorCodecServicePort`].

use super::interface::OperatorCodecServicePort;
use super::service::OperatorCodecService;
use crate::outbound::load::adapters::programs::concepts::pack_relations::interface::PackRelationsServicePort;
use crate::outbound::load::adapters::programs::concepts::pack_wire::interface::PackWireServicePort;
use instrumentation::Instruments;

/// Construct an [`OperatorCodecServicePort`] bound to the wire codec, relation catalog, and recorder.
pub(crate) fn new<
    W: PackWireServicePort<Instruments = I> + Clone,
    C: PackRelationsServicePort + Clone,
    I: Instruments,
>(
    wire: W,
    catalog: C,
    instruments: I,
) -> impl OperatorCodecServicePort<Instruments = I> + Clone {
    OperatorCodecService::new(wire, catalog, instruments)
}

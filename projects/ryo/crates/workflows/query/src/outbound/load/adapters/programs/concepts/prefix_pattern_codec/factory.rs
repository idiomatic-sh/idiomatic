//! Composition constructor for [`PrefixPatternCodecServicePort`].

use super::interface::PrefixPatternCodecServicePort;
use super::service::PrefixPatternCodecService;
use crate::outbound::load::adapters::programs::concepts::operator_codec::interface::OperatorCodecServicePort;
use crate::outbound::load::adapters::programs::concepts::pack_wire::interface::PackWireServicePort;
use instrumentation::Instruments;

/// Construct a [`PrefixPatternCodecServicePort`] bound to wire, operator codecs, and recorder.
pub(crate) fn new<
    W: PackWireServicePort<Instruments = I> + Clone,
    O: OperatorCodecServicePort<Instruments = I> + Clone,
    I: Instruments,
>(
    wire: W,
    operators: O,
    instruments: I,
) -> impl PrefixPatternCodecServicePort<Instruments = I> + Clone {
    PrefixPatternCodecService::new(wire, operators, instruments)
}

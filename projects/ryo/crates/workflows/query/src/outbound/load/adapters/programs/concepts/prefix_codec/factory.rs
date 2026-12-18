//! Composition constructor for [`PrefixCodecServicePort`].

use super::interface::PrefixCodecServicePort;
use super::service::PrefixCodecService;
use crate::outbound::load::adapters::programs::concepts::operator_codec::interface::OperatorCodecServicePort;
use crate::outbound::load::adapters::programs::concepts::pack_wire::interface::PackWireServicePort;
use crate::outbound::load::adapters::programs::concepts::prefix_pattern_codec::interface::PrefixPatternCodecServicePort;
use instrumentation::Instruments;

/// Construct a [`PrefixCodecServicePort`] bound to wire, operator, and pattern codecs and recorder.
pub(crate) fn new<
    W: PackWireServicePort<Instruments = I> + Clone,
    O: OperatorCodecServicePort<Instruments = I> + Clone,
    F: PrefixPatternCodecServicePort<Instruments = I> + Clone,
    I: Instruments,
>(
    wire: W,
    operators: O,
    patterns: F,
    instruments: I,
) -> impl PrefixCodecServicePort<Instruments = I> + Clone {
    PrefixCodecService::new(wire, operators, patterns, instruments)
}

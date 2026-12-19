//! Composition constructor for [`PrefixPatternCodecServicePort`].

use super::interface::PrefixPatternCodecServicePort;
use super::service::PrefixPatternCodecService;
use crate::domain::pack_cache::concepts::operator_codec::interface::OperatorCodecServicePort;
use crate::domain::pack_cache::concepts::pack_wire::interface::PackWireServicePort;
use instrumentation::Instruments;

/// Construct a [`PrefixPatternCodecServicePort`] bound to wire, operator codecs, and recorder.
pub(crate) fn new<W, O, I>(
    wire: W,
    operators: O,
    instruments: I,
) -> impl PrefixPatternCodecServicePort<Instruments = I> + Clone
where
    W: PackWireServicePort<Instruments = I> + Clone,
    O: OperatorCodecServicePort<Instruments = I> + Clone,
    I: Instruments,
{
    PrefixPatternCodecService::new(wire, operators, instruments)
}

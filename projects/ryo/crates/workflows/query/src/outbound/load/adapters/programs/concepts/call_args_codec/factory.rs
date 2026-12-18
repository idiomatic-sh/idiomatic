//! Composition constructor for [`CallArgsCodecServicePort`].

use super::interface::CallArgsCodecServicePort;
use super::service::CallArgsCodecService;
use crate::outbound::load::adapters::programs::concepts::operator_codec::interface::OperatorCodecServicePort;
use crate::outbound::load::adapters::programs::concepts::pack_wire::interface::PackWireServicePort;
use instrumentation::Instruments;

/// Construct a [`CallArgsCodecServicePort`] bound to the wire codec, operator codec, and recorder.
pub(crate) fn new<
    W: PackWireServicePort<Instruments = I> + Clone,
    O: OperatorCodecServicePort<Instruments = I> + Clone,
    I: Instruments,
>(
    wire: W,
    operators: O,
    instruments: I,
) -> impl CallArgsCodecServicePort<Instruments = I> + Clone {
    CallArgsCodecService::new(wire, operators, instruments)
}

//! Composition constructor for [`CallCodecServicePort`].

use super::interface::CallCodecServicePort;
use super::service::CallCodecService;
use crate::outbound::load::adapters::programs::concepts::call_args_codec::interface::CallArgsCodecServicePort;
use crate::outbound::load::adapters::programs::concepts::operator_codec::interface::OperatorCodecServicePort;
use crate::outbound::load::adapters::programs::concepts::pack_wire::interface::PackWireServicePort;
use instrumentation::Instruments;

/// Construct a [`CallCodecServicePort`] bound to wire, operator, and argument codecs and recorder.
pub(crate) fn new<
    W: PackWireServicePort<Instruments = I> + Clone,
    O: OperatorCodecServicePort<Instruments = I> + Clone,
    A: CallArgsCodecServicePort<Instruments = I> + Clone,
    I: Instruments,
>(
    wire: W,
    operators: O,
    arguments: A,
    instruments: I,
) -> impl CallCodecServicePort<Instruments = I> + Clone {
    CallCodecService::new(wire, operators, arguments, instruments)
}

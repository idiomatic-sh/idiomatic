//! Composition constructor for [`StepCodecServicePort`].

use super::interface::StepCodecServicePort;
use super::service::StepCodecService;
use crate::outbound::load::adapters::programs::concepts::operator_codec::interface::OperatorCodecServicePort;
use crate::outbound::load::adapters::programs::concepts::pack_wire::interface::PackWireServicePort;
use instrumentation::Instruments;

/// Construct a [`StepCodecServicePort`] bound to the wire codec, operator codec, and recorder.
pub(crate) fn new<
    W: PackWireServicePort<Instruments = I> + Clone,
    O: OperatorCodecServicePort<Instruments = I> + Clone,
    I: Instruments,
>(
    wire: W,
    operators: O,
    instruments: I,
) -> impl StepCodecServicePort<Instruments = I> + Clone {
    StepCodecService::new(wire, operators, instruments)
}

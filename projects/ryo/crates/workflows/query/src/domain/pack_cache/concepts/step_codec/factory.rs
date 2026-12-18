//! Composition constructor for [`StepCodecServicePort`].

use super::interface::StepCodecServicePort;
use super::service::StepCodecService;
use crate::domain::pack_cache::concepts::operator_codec::interface::OperatorCodecServicePort;
use crate::domain::pack_cache::concepts::pack_wire::interface::PackWireServicePort;
use instrumentation::Instruments;

/// Construct a [`StepCodecServicePort`] bound to the wire codec, operator codec, and recorder.
pub(crate) fn new<W, O, I>(
    wire: W,
    operators: O,
    instruments: I,
) -> impl StepCodecServicePort<Instruments = I> + Clone
where
    W: PackWireServicePort<Instruments = I> + Clone,
    O: OperatorCodecServicePort<Instruments = I> + Clone,
    I: Instruments,
{
    StepCodecService::new(wire, operators, instruments)
}

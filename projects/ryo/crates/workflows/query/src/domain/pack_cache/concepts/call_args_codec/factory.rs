//! Composition constructor for [`CallArgsCodecServicePort`].

use super::interface::CallArgsCodecServicePort;
use super::service::CallArgsCodecService;
use crate::domain::pack_cache::concepts::operator_codec::interface::OperatorCodecServicePort;
use crate::domain::pack_cache::concepts::pack_wire::interface::PackWireServicePort;
use instrumentation::Instruments;

/// Construct a [`CallArgsCodecServicePort`] bound to the wire codec, operator codec, and recorder.
pub(crate) fn new<W, O, I>(
    wire: W,
    operators: O,
    instruments: I,
) -> impl CallArgsCodecServicePort<Instruments = I> + Clone
where
    W: PackWireServicePort<Instruments = I> + Clone,
    O: OperatorCodecServicePort<Instruments = I> + Clone,
    I: Instruments,
{
    CallArgsCodecService::new(wire, operators, instruments)
}

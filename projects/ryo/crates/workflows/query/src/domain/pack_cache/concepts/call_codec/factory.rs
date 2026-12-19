//! Composition constructor for [`CallCodecServicePort`].

use super::interface::CallCodecServicePort;
use super::service::CallCodecService;
use crate::domain::pack_cache::concepts::call_args_codec::interface::CallArgsCodecServicePort;
use crate::domain::pack_cache::concepts::operator_codec::interface::OperatorCodecServicePort;
use crate::domain::pack_cache::concepts::pack_wire::interface::PackWireServicePort;
use instrumentation::Instruments;

/// Construct a [`CallCodecServicePort`] bound to wire, operator, and argument codecs and recorder.
pub(crate) fn new<W, O, A, I>(
    wire: W,
    operators: O,
    arguments: A,
    instruments: I,
) -> impl CallCodecServicePort<Instruments = I> + Clone
where
    W: PackWireServicePort<Instruments = I> + Clone,
    O: OperatorCodecServicePort<Instruments = I> + Clone,
    A: CallArgsCodecServicePort<Instruments = I> + Clone,
    I: Instruments,
{
    CallCodecService::new(wire, operators, arguments, instruments)
}

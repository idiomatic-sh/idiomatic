//! Composition constructor for [`PreparedCodecServicePort`].

use super::interface::PreparedCodecServicePort;
use super::service::PreparedCodecService;
use crate::outbound::load::adapters::programs::concepts::call_codec::interface::CallCodecServicePort;
use crate::outbound::load::adapters::programs::concepts::operator_codec::interface::OperatorCodecServicePort;
use crate::outbound::load::adapters::programs::concepts::pack_wire::interface::PackWireServicePort;
use crate::outbound::load::adapters::programs::concepts::prefix_codec::interface::PrefixCodecServicePort;
use crate::outbound::load::adapters::programs::concepts::step_codec::interface::StepCodecServicePort;
use instrumentation::Instruments;

/// Construct a [`PreparedCodecServicePort`] bound to its leaf codecs and recorder.
pub(crate) fn new<
    W: PackWireServicePort<Instruments = I> + Clone,
    O: OperatorCodecServicePort<Instruments = I> + Clone,
    L: CallCodecServicePort<Instruments = I> + Clone,
    S: StepCodecServicePort<Instruments = I> + Clone,
    P: PrefixCodecServicePort<Instruments = I> + Clone,
    I: Instruments,
>(
    wire: W,
    operators: O,
    calls: L,
    steps: S,
    prefixes: P,
    instruments: I,
) -> impl PreparedCodecServicePort<Instruments = I> + Clone {
    PreparedCodecService::new(wire, operators, calls, steps, prefixes, instruments)
}

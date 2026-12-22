//! Composition constructor for [`PreparedCodecServicePort`].

use super::super::super::types::{
    PreparedInstructions, PreparedPlanFormat, PreparedPlanPools, PreparedWireFormat,
};
use super::interface::PreparedCodecServicePort;
use super::service::PreparedCodecService;
use crate::domain::pack_cache::concepts::call_codec::interface::CallCodecServicePort;
use crate::domain::pack_cache::concepts::operator_codec::interface::OperatorCodecServicePort;
use crate::domain::pack_cache::concepts::pack_wire::interface::PackWireServicePort;
use crate::domain::pack_cache::concepts::prefix_codec::interface::PrefixCodecServicePort;
use crate::domain::pack_cache::concepts::step_codec::interface::StepCodecServicePort;
use instrumentation::Instruments;

/// Construct a [`PreparedCodecServicePort`] bound to its leaf codecs and recorder.
pub(crate) fn new<W, O, L, S, P, I>(
    wire: W,
    operators: O,
    calls: L,
    steps: S,
    prefixes: P,
    instruments: I,
) -> impl PreparedCodecServicePort<Instruments = I> + Clone
where
    W: PackWireServicePort<Instruments = I> + Clone,
    O: OperatorCodecServicePort<Instruments = I> + Clone,
    L: CallCodecServicePort<Instruments = I> + Clone,
    S: StepCodecServicePort<Instruments = I> + Clone,
    P: PrefixCodecServicePort<Instruments = I> + Clone,
    I: Instruments,
{
    PreparedCodecService::new(
        PreparedPlanFormat {
            encoding: PreparedWireFormat { wire, operators },
            pools: PreparedPlanPools {
                instructions: PreparedInstructions { calls, steps },
                prefixes,
            },
        },
        instruments,
    )
}

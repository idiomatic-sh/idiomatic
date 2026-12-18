//! Composition constructor for [`FrameCodecServicePort`].

use super::interface::FrameCodecServicePort;
use super::service::FrameCodecService;
use crate::outbound::load::adapters::programs::concepts::program_codec::interface::ProgramCodecServicePort;
use instrumentation::Instruments;
use ryo_programs::load::types::Programs;
use ryo_programs::program_snapshot::types::{ProgramsRestoreFault, ProgramsSnapshot};

/// Construct a [`FrameCodecServicePort`] bound to the payload codec, domain restorer, and recorder.
pub(crate) fn new<
    P: ProgramCodecServicePort<Instruments = I>,
    R: Fn(ProgramsSnapshot) -> Result<Programs, ProgramsRestoreFault> + Send + Sync,
    I: Instruments,
>(
    payload: P,
    restore: R,
    instruments: I,
) -> impl FrameCodecServicePort<Instruments = I> {
    FrameCodecService::new(payload, restore, instruments)
}

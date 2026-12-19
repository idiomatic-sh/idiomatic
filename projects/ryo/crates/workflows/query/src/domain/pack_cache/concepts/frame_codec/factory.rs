//! Composition constructor for [`FrameCodecServicePort`].

use super::interface::FrameCodecServicePort;
use super::service::FrameCodecService;
use crate::domain::pack_cache::concepts::program_codec::interface::ProgramCodecServicePort;
use instrumentation::Instruments;
use ryo_programs::load::types::Programs;
use ryo_programs::program_snapshot::types::{ProgramsRestoreFault, ProgramsSnapshot};

/// Construct a [`FrameCodecServicePort`] bound to the payload codec, domain restorer, and recorder.
pub(crate) fn new<P, R, I>(
    payload: P,
    restore: R,
    instruments: I,
) -> impl FrameCodecServicePort<Instruments = I>
where
    P: ProgramCodecServicePort<Instruments = I>,
    R: Fn(ProgramsSnapshot) -> Result<Programs, ProgramsRestoreFault> + Send + Sync,
    I: Instruments,
{
    FrameCodecService::new(payload, restore, instruments)
}

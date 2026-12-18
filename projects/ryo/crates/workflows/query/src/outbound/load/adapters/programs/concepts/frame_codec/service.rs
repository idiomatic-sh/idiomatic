//! Bound program payload codec and checksummed frame conversion.

use super::super::super::constants::PACK_FILE_HEADER;
use super::super::super::schemas;
use super::super::super::types::{PackDecodeFault, PackVersion, VersionLabel};
use super::super::pack_wire::types::WireBytes;
use super::super::program_codec::interface::ProgramCodecServicePort;
use super::interface::FrameCodecServicePort;
use crate::outbound::load::types::{EncodedPack, PackBuildIdentity, PackFrameFault, PackGroupKey};
use instrumentation::Instruments;
use ryo_programs::load::types::Programs;
use ryo_programs::program_snapshot::types::{ProgramsRestoreFault, ProgramsSnapshot};

/// Maps a binary payload decode fault into [`PackFrameFault`].
const fn map_decode_fault(fault: PackDecodeFault) -> PackFrameFault {
    match fault {
        PackDecodeFault::InvalidPayload => PackFrameFault::InvalidPayload,
        PackDecodeFault::InvalidDomain => PackFrameFault::InvalidDomain,
    }
}

/// The checksummed postcard envelope around the selected binary payload format.
#[derive(Debug)]
pub(super) struct FrameCodecService<P, R, I> {
    /// Payload format for both cache hits and misses.
    payload: P,
    /// Validates and restores a decoded snapshot.
    restore: R,
    /// Recorder shared with the payload codec and load adapter.
    instruments: I,
}

impl<
    P: ProgramCodecServicePort<Instruments = I>,
    R: Fn(ProgramsSnapshot) -> Result<Programs, ProgramsRestoreFault> + Send + Sync,
    I: Instruments,
> FrameCodecService<P, R, I>
{
    /// Bind the payload format once for the cache lifetime.
    pub(super) const fn new(payload: P, restore: R, instruments: I) -> Self {
        Self {
            payload,
            restore,
            instruments,
        }
    }
}

impl<
    P: ProgramCodecServicePort<Instruments = I>,
    R: Fn(ProgramsSnapshot) -> Result<Programs, ProgramsRestoreFault> + Send + Sync,
    I: Instruments,
> FrameCodecServicePort for FrameCodecService<P, R, I>
{
    type Instruments = I;
    const VERSION: PackVersion = PackVersion {
        frame: VersionLabel(PACK_FILE_HEADER),
        payload: VersionLabel(P::PAYLOAD_VERSION),
    };

    fn encode_pack(
        &self,
        build: &PackBuildIdentity,
        group_key: PackGroupKey,
        programs: &Programs,
    ) -> Result<EncodedPack, PackFrameFault> {
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::encode_pack)).into(),
            || {
                let encoded_payload = self.payload.encode_programs_payload(programs)?;
                schemas::frame_payload(build, group_key, encoded_payload)
            },
        )
    }

    fn decode_pack(
        &self,
        frame: EncodedPack,
        expected_build: &PackBuildIdentity,
        expected_key: PackGroupKey,
    ) -> Result<Programs, PackFrameFault> {
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::decode_pack)).into(),
            || {
                let payload = schemas::checked_payload(
                    WireBytes(frame.0.as_slice()),
                    expected_build,
                    expected_key,
                )?;
                let snapshot = self
                    .payload
                    .decode_programs_payload(payload)
                    .map_err(map_decode_fault)?;
                drop(frame);
                (self.restore)(snapshot).map_err(|_err| PackFrameFault::InvalidDomain)
            },
        )
    }
}

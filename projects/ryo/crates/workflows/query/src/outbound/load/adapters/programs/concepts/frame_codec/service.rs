//! Bound program payload codec and checksummed frame conversion.
use super::super::super::schemas::{checked_payload, frame_payload};
use super::super::super::types::{EncodedPack, PackDecodeFault, PackFrameFault, PackGroupKey};
use super::super::program_codec::interface::ProgramCodec;
use crate::outbound::load::types::PackBuildIdentity;
use ryo_programs::{Programs, restore_programs};

/// Maps a binary payload decode fault into [`PackFrameFault`].
const fn map_decode_fault(fault: PackDecodeFault) -> PackFrameFault {
    match fault {
        PackDecodeFault::InvalidPayload => PackFrameFault::InvalidPayload,
        PackDecodeFault::InvalidDomain => PackFrameFault::InvalidDomain,
    }
}

/// Store and retrieve whole compiled groups in the selected disk format.
pub(in crate::outbound::load) trait FrameCodec: Send + Sync {
    /// Recorder shared with the programs adapter.
    type Instruments: instrumentation::Instruments;
    /// Encode a refusal-free group for atomic persistence.
    fn encode_pack(
        &self,
        build: &PackBuildIdentity,
        group_key: PackGroupKey,
        programs: &Programs,
    ) -> Result<EncodedPack, PackFrameFault>;
    /// Decodes and validates a checksummed `.ryopack` frame into [`Programs`], dropping the raw
    /// frame bytes before domain restoration to bound peak heap usage.
    ///
    /// # Errors
    ///
    /// Returns [`PackFrameFault`] on short input, checksum mismatch, header/version mismatch,
    /// build/group-key mismatch, trailing bytes, or invalid domain indices.
    fn decode_pack(
        &self,
        frame: EncodedPack,
        expected_build: &PackBuildIdentity,
        expected_key: PackGroupKey,
    ) -> Result<Programs, PackFrameFault>;
}

/// The checksummed postcard envelope around the selected binary payload format.
#[derive(Debug)]
pub(in crate::outbound::load) struct FrameCodecService<P> {
    /// Payload format for both cache hits and misses.
    payload: P,
}

impl<P: ProgramCodec> FrameCodecService<P> {
    /// Bind the payload format once for the cache lifetime.
    pub(in crate::outbound::load) const fn new(payload: P) -> Self {
        Self { payload }
    }
}

impl<P: ProgramCodec> FrameCodec for FrameCodecService<P> {
    type Instruments = P::Instruments;

    fn encode_pack(
        &self,
        build: &PackBuildIdentity,
        group_key: PackGroupKey,
        programs: &Programs,
    ) -> Result<EncodedPack, PackFrameFault> {
        let encoded_payload = self
            .payload
            .encode_programs_payload(programs)
            .map_err(|_err| PackFrameFault::InvalidDomain)?;
        frame_payload(build, group_key, encoded_payload)
    }
    fn decode_pack(
        &self,
        frame: EncodedPack,
        expected_build: &PackBuildIdentity,
        expected_key: PackGroupKey,
    ) -> Result<Programs, PackFrameFault> {
        let payload = checked_payload(frame.0.as_slice(), expected_build, expected_key)?;
        let snapshot = self
            .payload
            .decode_programs_payload(payload)
            .map_err(map_decode_fault)?;
        drop(frame);
        restore_programs(snapshot).map_err(|_err| PackFrameFault::InvalidDomain)
    }
}

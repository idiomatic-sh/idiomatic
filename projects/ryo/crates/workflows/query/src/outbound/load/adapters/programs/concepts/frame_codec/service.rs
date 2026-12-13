//! Bound program payload codec and checksummed frame conversion.
use super::super::super::schemas::{checked_payload, frame_payload};
use super::super::super::types::{
    EncodedPack, PackDecodeFault, PackFrameFault, PackGroupKey, PackVersion, VersionLabel,
};
use super::super::program_codec::service::ProgramCodec;
use crate::outbound::load::types::PackBuildIdentity;
use ryo_programs::{Programs, ProgramsRestoreFault, ProgramsSnapshot};

/// Maps a binary payload decode fault into [`PackFrameFault`].
const fn map_decode_fault(fault: PackDecodeFault) -> PackFrameFault {
    match fault {
        PackDecodeFault::InvalidPayload => PackFrameFault::InvalidPayload,
        PackDecodeFault::InvalidDomain => PackFrameFault::InvalidDomain,
    }
}

/// Domain restoration selected by the cache factory. Restorers sharing a build
/// and format must accept the same snapshots and produce equivalent programs.
pub(in crate::outbound::load) trait RestorePrograms: Send + Sync {
    /// Validate and restore the decoded snapshot.
    fn restore(&self, snapshot: ProgramsSnapshot) -> Result<Programs, ProgramsRestoreFault>;
}

impl<F> RestorePrograms for F
where
    F: Fn(ProgramsSnapshot) -> Result<Programs, ProgramsRestoreFault> + Send + Sync,
{
    fn restore(&self, snapshot: ProgramsSnapshot) -> Result<Programs, ProgramsRestoreFault> {
        self(snapshot)
    }
}

/// Store and retrieve whole compiled groups in the selected disk format.
pub(in crate::outbound::load) trait FrameCodec: Send + Sync {
    /// Recorder shared with the programs adapter.
    type Instruments: instrumentation::Instruments;
    /// Changes whenever the frame or payload is incompatible.
    const VERSION: PackVersion;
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
pub(in crate::outbound::load) struct FrameCodecService<P, R, I> {
    /// Payload format for both cache hits and misses.
    payload: P,
    /// Validates and restores a decoded snapshot.
    restore: R,
    /// Recorder shared with the payload codec and load adapter.
    instruments: I,
}

impl<P: ProgramCodec<Instruments = I>, R: RestorePrograms, I: instrumentation::Instruments>
    FrameCodecService<P, R, I>
{
    /// Bind the payload format once for the cache lifetime.
    pub(in crate::outbound::load) const fn new(payload: P, restore: R, instruments: I) -> Self {
        Self {
            payload,
            restore,
            instruments,
        }
    }
}

impl<P: ProgramCodec<Instruments = I>, R: RestorePrograms, I: instrumentation::Instruments>
    FrameCodec for FrameCodecService<P, R, I>
{
    type Instruments = I;
    const VERSION: PackVersion = PackVersion {
        frame: VersionLabel(super::super::super::constants::PACK_FILE_HEADER),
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
                frame_payload(build, group_key, encoded_payload)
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
                let payload = checked_payload(frame.0.as_slice(), expected_build, expected_key)?;
                let snapshot = self
                    .payload
                    .decode_programs_payload(payload)
                    .map_err(map_decode_fault)?;
                drop(frame);
                self.restore
                    .restore(snapshot)
                    .map_err(|_err| PackFrameFault::InvalidDomain)
            },
        )
    }
}

//! Contract for framing and restoring compiled rule-pack groups.

use crate::outbound::load::adapters::programs::types::PackVersion;
use crate::outbound::load::types::{EncodedPack, PackBuildIdentity, PackFrameFault, PackGroupKey};
use instrumentation::Instruments;
use ryo_programs::load::types::Programs;

/// Store and retrieve whole compiled groups in the selected disk format.
pub(crate) trait FrameCodecServicePort: Send + Sync {
    /// Recorder shared with the programs adapter.
    type Instruments: Instruments;

    /// Changes whenever the frame or payload is incompatible.
    const VERSION: PackVersion;

    /// Encode a refusal-free group for atomic persistence.
    ///
    /// # Errors
    ///
    /// Returns [`PackFrameFault`] if the group cannot be snapshotted, encoded, or framed.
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

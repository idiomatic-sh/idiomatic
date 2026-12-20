//! Contract for binary wire encoding and decoding of [`ProgramsSnapshot`].

use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use crate::domain::pack_cache::types::{PackDecodeFault, PackFrameFault, VersionLabel};
use instrumentation::Instruments;
use ryo_programs::load::types::Programs;
use ryo_programs::program_snapshot::types::ProgramsSnapshot;

/// Binary wire codec for [`ProgramsSnapshot`].
pub(crate) trait ProgramCodecServicePort: Send + Sync {
    /// Recorder selected by the composition root.
    type Instruments: Instruments;

    /// Stable identifier for this binary payload layout.
    const PAYLOAD_VERSION: VersionLabel;

    /// Encode a refusal-free group and release the snapshot before framing.
    ///
    /// # Errors
    ///
    /// Returns [`PackFrameFault::SnapshotRefused`] when the group cannot be snapshotted or
    /// [`PackFrameFault::InvalidOrdinal`] when a relation ordinal is out of range.
    fn encode_programs_payload(
        &self,
        programs: &Programs,
    ) -> Result<WireOwnedBytes, PackFrameFault>;

    /// Decode a compact binary payload buffer directly into [`ProgramsSnapshot`], verifying exact
    /// consumption of every byte.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on unknown tags, trailing bytes, or invalid ordinals.
    fn decode_programs_payload(
        &self,
        raw: WireBytes<'_>,
    ) -> Result<ProgramsSnapshot, PackDecodeFault>;
}

//! Snapshot extraction and binary program payload contracts.
use super::super::super::types::PackDecodeFault;
use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use ryo_programs::ProgramsSnapshot;

/// Extract a portable snapshot before writing a compiled group.
pub(in crate::outbound::load) trait SnapshotPrograms:
    Send + Sync
{
    /// Recorder shared with the payload codec.
    type Instruments: instrumentation::Instruments;
    /// Snapshot only persistable programs.
    fn snapshot_programs(
        &self,
        programs: &ryo_programs::Programs,
    ) -> Result<ProgramsSnapshot, ryo_programs::ProgramsSnapshotFault>;
}

impl<I: instrumentation::Instruments> SnapshotPrograms for ryo_programs::ProgramSnapshots<I> {
    type Instruments = I;
    fn snapshot_programs(
        &self,
        programs: &ryo_programs::Programs,
    ) -> Result<ProgramsSnapshot, ryo_programs::ProgramsSnapshotFault> {
        ryo_programs::ProgramSnapshots::snapshot_programs(self, programs)
    }
}

/// Binary wire codec for [`ryo_programs::ProgramsSnapshot`].
pub(in crate::outbound::load) trait ProgramCodec: Send + Sync {
    /// Recorder selected by the load factory.
    type Instruments: instrumentation::Instruments;
    /// Encode a refusal-free group and release the snapshot before framing.
    fn encode_programs_payload(
        &self,
        programs: &ryo_programs::Programs,
    ) -> Result<WireOwnedBytes, ryo_programs::ProgramsSnapshotFault>;
    /// Decode a compact binary payload buffer directly into [`ProgramsSnapshot`], verifying exact
    /// consumption of every byte.
    fn decode_programs_payload(
        &self,
        raw: WireBytes<'_>,
    ) -> Result<ProgramsSnapshot, PackDecodeFault>;
}

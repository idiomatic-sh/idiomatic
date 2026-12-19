//! Composition constructor for [`ProgramCodecServicePort`].

use super::interface::ProgramCodecServicePort;
use super::service::ProgramCodecService;
use crate::domain::pack_cache::concepts::call_codec::interface::CallCodecServicePort;
use crate::domain::pack_cache::concepts::operator_codec::interface::OperatorCodecServicePort;
use crate::domain::pack_cache::concepts::pack_wire::interface::PackWireServicePort;
use crate::domain::pack_cache::concepts::prepared_codec::interface::PreparedCodecServicePort;
use instrumentation::Instruments;
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort;

/// Construct a [`ProgramCodecServicePort`] bound to its leaf codecs, snapshotter, and recorder.
pub(crate) fn new<W, O, L, D, X, I>(
    wire: W,
    operators: O,
    calls: L,
    plans: D,
    snapshots: X,
    instruments: I,
) -> impl ProgramCodecServicePort<Instruments = I> + Clone
where
    W: PackWireServicePort<Instruments = I> + Clone,
    O: OperatorCodecServicePort<Instruments = I> + Clone,
    L: CallCodecServicePort<Instruments = I> + Clone,
    D: PreparedCodecServicePort<Instruments = I> + Clone,
    X: ProgramSnapshotServicePort<Instruments = I> + Send + Sync + Clone,
    I: Instruments,
{
    ProgramCodecService::new(wire, operators, calls, plans, snapshots, instruments)
}

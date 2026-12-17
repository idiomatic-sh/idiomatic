//! Public snapshot behavior.
use crate::fixtures;
use instrumentation::Off;
use ryo_programs::load::types::ProgramAbsentWordView;
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort as _;

#[test]
fn restores_reserved_ids_and_rejects_refusals() {
    let codec = fixtures::codec();
    let words = fixtures::seeded();
    let snapshot = codec.snapshot_programs(&words).expect("valid symbols");
    assert_eq!(u32::from(snapshot.absent), 1);
    let restored = codec
        .restore_programs(snapshot)
        .expect("dictionary restored");
    assert_eq!(u32::from(ProgramAbsentWordView::from(&restored).0), 1);
    let loaded = fixtures::load(&fixtures::loader(Off));
    assert_eq!(
        codec.snapshot_programs(&loaded.programs).unwrap_err(),
        ryo_programs::program_snapshot::types::ProgramsSnapshotFault::HasRefusals
    );
}

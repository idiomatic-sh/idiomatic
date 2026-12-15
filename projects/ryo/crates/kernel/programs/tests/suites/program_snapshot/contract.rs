//! Public snapshot behavior.
use crate::fixtures;
#[test]
fn restores_reserved_ids_and_rejects_refusals() {
    use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort as _;
    let codec = fixtures::codec();
    let words = fixtures::seeded();
    let snapshot = codec.snapshot_programs(&words).expect("valid symbols");
    assert_eq!(u32::from(snapshot.absent), 1);
    let restored = codec
        .restore_programs(snapshot)
        .expect("dictionary restored");
    assert_eq!(u32::from(ryo_programs::absent_word(&restored)), 1);
    let loaded = fixtures::load(&fixtures::loader(instrumentation::Off));
    assert_eq!(
        codec.snapshot_programs(&loaded.programs).unwrap_err(),
        ryo_programs::ProgramsSnapshotFault::HasRefusals
    );
}

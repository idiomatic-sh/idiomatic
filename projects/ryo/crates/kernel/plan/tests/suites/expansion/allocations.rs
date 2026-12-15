//! Expand an empty pack repeatedly and retain no scope state.
use dhat::Profiler;
use ryo_plan::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
#[test]
fn empty_packs_do_not_retain_scopes() {
    if !crate::isolated(concat!(
        module_path!(),
        "::empty_packs_do_not_retain_scopes"
    )) {
        return;
    }
    let (service, pack) = crate::builder::empty_pack();
    let _prof = Profiler::builder().testing().build();
    let before = crate::blocks();
    let retained = crate::live_bytes();
    let packs = 256_u64;
    for _ in 0..packs {
        let value = service.expand(ExpandRequest {
            pack: &pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        });
        assert_eq!(value.rules.len(), 0);
        assert_eq!(value.unplanned.len(), 0);
    }
    assert_eq!(crate::live_bytes(), retained);
    // Each expanded pack may allocate its empty, shared output shape once.
    assert!(crate::blocks() <= before + packs);
}

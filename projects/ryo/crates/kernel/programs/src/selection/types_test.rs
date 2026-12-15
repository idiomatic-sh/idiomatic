//! Each constructor exposes exactly the observer installed by the caller.
use super::types::{BindParts, LoadParts, SnapshotParts};
use instrumentation::recording::Recorder;
#[test]
fn each_record_lends_the_original_recorder() {
    let load = LoadParts {
        parse: (),
        lower: (),
        prepare: (),
        terms: (),
        catalog: (),
        dictionaries: (),
        instruments: Recorder::default(),
    };
    assert!(std::ptr::eq(load.as_ref(), &raw const load.instruments));
    let bind = BindParts {
        lower: (),
        prepare: (),
        catalog: (),
        dictionaries: (),
        instruments: Recorder::default(),
    };
    assert!(std::ptr::eq(bind.as_ref(), &raw const bind.instruments));
    let snapshot = SnapshotParts {
        plan_codec: (),
        dictionaries: (),
        instruments: Recorder::default(),
    };
    assert!(std::ptr::eq(
        snapshot.as_ref(),
        &raw const snapshot.instruments
    ));
}

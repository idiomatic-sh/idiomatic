//! Compare independently captured Django postings with the public lookup functions.
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_replay::{Capture, OperationId};
use ryo_table::row_lookup::interface::RowLookupServicePort as _;
use ryo_table::row_lookup::types::{IndexKey, IndexSpare};
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::types::RowNumber;
use std::path::Path;
#[derive(serde::Deserialize)]
struct Recording {
    index: Index,
}
#[derive(serde::Deserialize)]
struct Index {
    keys: Vec<u64>,
    probes: Vec<(u64, Vec<u32>)>,
}
#[test]
fn django_index_returns_captured_rows() {
    let capture = Capture::load(&Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/row_lookup/django"),
    ))
    .expect("digest checked capture");
    let index = crate::capture::fixture::<Recording>(&capture)
        .expect("decode capture")
        .index;
    crate::capture::check_count(
        &capture,
        OperationId::new("table.row_lookup.get"),
        index.probes.len(),
    )
    .expect("all captured get operations");
    assert_eq!(index.keys.len(), 1_043, "source rows in the pinned index");
    assert_eq!(index.probes.len(), 7, "all observed probes before release");
    let mut indexes = ryo_table::row_lookup::factory::new(Off, IndexSpare::default());
    let built = indexes.build(index.keys.into_iter().map(IndexKey::from));
    for (key, expected) in index.probes {
        assert_eq!(
            indexes.get(&built, key.into()).0,
            expected
                .into_iter()
                .map(RowNumber::from)
                .collect::<Vec<_>>()
                .as_slice()
        );
    }
    assert!(
        indexes.get(&built, u64::MAX.into()).0.is_empty(),
        "separate absent-key contract"
    );
}

#[test]
fn public_factory_preserves_the_selected_lookup_recorder() {
    let recorder = Recorder::default();
    let table = ryo_table::factory::new(
        Off,
        ryo_table::row_key::factory::new(Off),
        ryo_table::row_lookup::factory::new(recorder.clone(), IndexSpare::default()),
    );
    let mut lookup = table.row_lookup();
    let index = lookup.build([2, 7, 2].map(IndexKey::from).into_iter());
    assert_eq!(lookup.get(&index, 2.into()).0, [0, 2].map(RowNumber::from));
    let events = recorder.snapshot().expect("closed lookup measurements");
    let points = &events.threads[&std::thread::current().id()].points;
    assert_eq!(points["table.row_lookup.build"].counts["rows_in"], 3);
}

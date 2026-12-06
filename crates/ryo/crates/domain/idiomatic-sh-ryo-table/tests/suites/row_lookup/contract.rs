//! Compare independently captured Django postings with the public lookup functions.
use ryo_table::{IndexKey, IndexSpare, RowNumber, row_lookup::service};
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
    let capture = ryo_replay::Capture::load(&ryo_replay::Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/row_lookup/django-index"),
    ))
    .expect("digest checked capture");
    let index = crate::support::row_lookup::builder::fixture::<Recording>(&capture)
        .expect("decode capture")
        .index;
    crate::support::row_lookup::builder::check_count(
        &capture,
        ryo_replay::OperationId::new("table.row_lookup.get"),
        index.probes.len(),
    )
    .expect("all captured get operations");
    assert_eq!(index.keys.len(), 1_043, "source rows in the pinned index");
    assert_eq!(index.probes.len(), 7, "all observed probes before release");
    let keys: Vec<_> = index.keys.into_iter().map(IndexKey::from).collect();
    let built = service::from_keys(
        keys.len().into(),
        keys,
        &mut IndexSpare::default(),
        &ryo_measure::instruments::service::off(),
    );
    for (key, expected) in index.probes {
        assert_eq!(
            service::get(&built, key.into()).0,
            expected
                .into_iter()
                .map(RowNumber::from)
                .collect::<Vec<_>>()
                .as_slice()
        );
    }
    assert!(
        service::get(&built, u64::MAX.into()).0.is_empty(),
        "separate absent-key contract"
    );
}

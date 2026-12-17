//! Compare each relation's complete answer to its independent fixture rows.
use crate::cases::Case;
use crate::fixtures::contract::{Reading, SampleText};
use crate::fixtures::reading::Expected;
use ryo_language::CatalogMembership;
use ryo_language::RelationsItem;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_replay::PointProbe;

/// Fixture files with paths relative to their relation folder.
pub(crate) struct Source {
    /// Each file has its own syntax tree, symbols and source coordinates.
    pub(crate) files: &'static [(&'static str, &'static str)],
    /// Typed rows for the complete group of files.
    pub(crate) expected: Expected,
    /// Exact coverage, including the cause and scope of partial answers.
    pub(crate) answer: FactAnswer,
}

/// Read each file through the worker and compare the full multiset of rows.
pub(crate) fn check(
    source: &Source,
    read_file: impl Fn(SourcePath<'_>, SampleText) -> Result<Reading, WalkError>,
) -> usize {
    let folder = source.expected.relation;
    assert_ne!(source.files.len(), 0_usize);
    let mut rows = Vec::new();
    for &(name, text) in source.files {
        let path = format!("{folder}/{name}");
        let read =
            read_file(SourcePath::from(path.as_str()), SampleText(text)).expect("walk failed");
        assert_eq!(read.answer, source.answer, "{path}");
        rows.extend(read.rows);
    }
    rows.sort();
    assert_eq!(rows, source.expected.rows, "{folder}");
    rows.len()
}

/// Replay the first pinned input with independent worker and storage recorders.
pub(crate) fn check_projection<R>(cases: &[Case<Source, usize, ()>], name: &'static str)
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
{
    let point = PointProbe::new(name);
    let reader = crate::fixtures::contracts::probe(point.worker(), point.storage());
    let sample = (cases.first().expect("relation fixture").input)();
    let count = check(&sample, |path, text| {
        point
            .verify_once(|| reader.reading::<R>(path, text))
            .expect("worker records the projection once")
    });
    assert_ne!(count, 0, "a measured projection must produce rows");
}
